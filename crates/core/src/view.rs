use serde::{Deserialize, Serialize};

use crate::{
	atoms::AtomId,
	document::{Area, Ctx, Document, Refusal},
	layer::{Content, Kind, LayerId, RevertRecord},
};

/// What the editor shows: the projection of the active branch with its layers' states.
///
/// Offsets count characters of `text`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct View {
	pub text: String,
	pub editable: bool,
	/// Where uncomputable spans were hidden, in text order.
	pub hidden: Vec<Hidden>,
	pub marks: Vec<Mark>,
	/// Boundaries of floating classification areas whose layer's markings are shown.
	pub boundaries: Vec<Boundary>,
	/// The active branch's layers, bottom to top.
	pub layers: Vec<LayerView>,
	pub can_undo: bool,
	pub can_redo: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct Hidden {
	pub at: usize,
	/// How many characters the hidden span holds with every layer applied.
	pub size: usize,
}

/// A marked range, or a zero-width marker where `from == to`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct Mark {
	pub layer: LayerId,
	pub area: usize,
	pub from: usize,
	pub to: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct Boundary {
	pub at: usize,
	pub layer: LayerId,
	pub start: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct LayerView {
	pub id: LayerId,
	pub label: String,
	pub kind: Kind,
	pub floating: bool,
	pub applied: bool,
	pub shown: bool,
	pub active: bool,
	/// The layer this one was replayed from, and its label.
	pub origin: Option<LayerId>,
	pub origin_label: Option<String>,
	pub areas: Vec<AreaView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub struct AreaView {
	pub index: usize,
	pub input: String,
	pub output: String,
	pub reverts: Vec<RevertRecord>,
}

impl Document {
	pub fn view(&self) -> View {
		let ctx = self.ctx(false);
		let all = self.ctx(true);
		let order = self.atoms.order();
		let regions = hidden_regions(&ctx);

		let mut present = vec![false; order.len()];
		let mut offset_before = Vec::with_capacity(order.len() + 1);
		let mut text = String::new();
		let mut count = 0;
		let mut r = 0;
		for (i, &a) in order.iter().enumerate() {
			offset_before.push(count);
			while r < regions.len() && regions[r].1 < i {
				r += 1;
			}
			let hidden = r < regions.len() && regions[r].0 <= i;
			// spec: STK#computability
			if ctx.visible(a) && !hidden {
				present[i] = true;
				text.push(self.atoms.char(a));
				count += 1;
			}
		}
		offset_before.push(count);

		// spec: LST#previews
		let hidden = regions
			.iter()
			.map(|&(lo, hi)| Hidden {
				at: offset_before[lo],
				size: order[lo..=hi].iter().filter(|&&a| all.visible(a)).count(),
			})
			.collect();

		let ranges = |atoms: &[AtomId]| {
			let mut out: Vec<(usize, usize)> = Vec::new();
			for &a in atoms {
				let i = self.atoms.index(a);
				if !present[i] {
					continue;
				}
				let o = offset_before[i];
				match out.last_mut() {
					Some(last) if last.1 == o => last.1 = o + 1,
					_ => out.push((o, o + 1)),
				}
			}
			out
		};

		let mut marks = Vec::new();
		let mut boundaries = Vec::new();
		let mut layers = Vec::new();
		let active = ctx.active();
		for (i, layer) in ctx.layers.iter().enumerate() {
			let shown = ctx.shown[i];
			let mut areas = Vec::new();
			let mut mark = |area: usize, (from, to): (usize, usize)| {
				marks.push(Mark {
					layer: layer.id,
					area,
					from,
					to,
				})
			};
			match &layer.content {
				Content::Transformation { .. } | Content::Fixed { .. } => {
					let transformation = matches!(layer.content, Content::Transformation { .. });
					for (k, area) in ctx.areas(i).iter().enumerate() {
						if shown {
							// spec: LST#transformation-layer-states
							let atoms = if transformation && ctx.applied[i] {
								&area.output
							} else {
								&area.input
							};
							for range in ranges(atoms) {
								mark(k, range);
							}
							// spec: LST#markings
							if transformation && ctx.applied[i] && area.output.is_empty() {
								let (lo, _) = area.input_block(ctx.atoms).expect("area not empty");
								if present_or_free(&regions, lo) {
									mark(k, (offset_before[lo], offset_before[lo]));
								}
							}
						}
						areas.push(AreaView {
							index: k,
							input: self.atoms.text(area.input.iter().copied()),
							output: if transformation {
								self.atoms.text(area.output.iter().copied())
							} else {
								self.atoms.text(area.input.iter().copied())
							},
							reverts: reverts_of(layer, area),
						});
					}
				}
				Content::Floating { .. } => {
					for (k, (_, atoms)) in ctx.floating_areas(i).iter().enumerate() {
						let covered = ranges(atoms);
						if covered.is_empty() {
							continue;
						}
						if shown {
							for &range in &covered {
								mark(k, range);
							}
							boundaries.push(Boundary {
								at: covered[0].0,
								layer: layer.id,
								start: true,
							});
							boundaries.push(Boundary {
								at: covered[covered.len() - 1].1,
								layer: layer.id,
								start: false,
							});
						}
						let text: String = atoms
							.iter()
							.filter(|&&a| present[self.atoms.index(a)])
							.map(|&a| self.atoms.char(a))
							.collect();
						areas.push(AreaView {
							index: k,
							input: text.clone(),
							output: text,
							reverts: Vec::new(),
						});
					}
				}
			}
			layers.push(LayerView {
				id: layer.id,
				label: layer.label(),
				kind: layer.content.kind(),
				floating: layer.content.is_floating(),
				applied: ctx.applied[i],
				shown,
				active: active == Some(i),
				origin: layer.origin,
				origin_label: layer.origin.map(|o| self.layer(o).label()),
				areas,
			});
		}

		let editable = self.is_editable();
		let active = self.active_layer().map(|l| self.layer(l));
		View {
			text,
			editable,
			hidden,
			marks,
			boundaries,
			layers,
			can_undo: editable && active.is_some_and(|l| !l.finished && l.done > 0),
			can_redo: editable && active.is_some_and(|l| !l.finished && l.done < l.history.len()),
		}
	}

	/// The active branch's projection as plain text.
	// spec: DOC#export
	pub fn export(&self) -> Result<String, Refusal> {
		let view = self.view();
		if view.hidden.is_empty() {
			Ok(view.text)
		} else {
			Err(Refusal::PartlyComputable)
		}
	}
}

fn present_or_free(regions: &[(usize, usize)], i: usize) -> bool {
	!regions.iter().any(|&(lo, hi)| lo <= i && i <= hi)
}

fn reverts_of(layer: &crate::layer::Layer, area: &Area) -> Vec<RevertRecord> {
	layer.history[..layer.done]
		.iter()
		.filter_map(|e| {
			let r = e.revert.as_ref()?;
			area.input
				.iter()
				.chain(&area.output)
				.any(|&a| e.touches(a))
				.then(|| r.clone())
		})
		.collect()
}

/// The global index ranges, sorted and disjoint, that are uncomputable with the layers' states:
/// each overlapped piece of an unapplied layer's areas, grown to cover the areas above that
/// depend on it.
// spec: STK#computability
pub(crate) fn hidden_regions(ctx: &Ctx) -> Vec<(usize, usize)> {
	let n = ctx.layers.len();
	let atoms = ctx.atoms;
	let mut regions = Vec::new();
	for u in 0..n {
		if ctx.kind(u) != Kind::Transformation || ctx.applied[u] {
			continue;
		}
		// spec: STK#overlap
		let above: Vec<Area> = (u + 1..n)
			.filter(|&m| !ctx.floating(m) && ctx.applied[m])
			.flat_map(|m| ctx.areas(m))
			.collect();
		let marked_above =
			|x: AtomId| (u + 1..n).any(|m| !ctx.floating(m) && ctx.layers[m].content.marks(x));
		for area in ctx.areas(u) {
			let mut seeds = Vec::new();
			for &x in &area.output {
				let removed_above = ctx.remover(x).is_some_and(|r| r > u && ctx.applied[r]);
				if removed_above || marked_above(x) {
					let i = atoms.index(x);
					seeds.push((i, i));
				}
			}
			if let Some(block) = area.input_block(atoms)
				&& above.iter().any(|b| ctx.spans_across(b, block))
			{
				seeds.push(block);
			}
			for mut region in seeds {
				loop {
					let mut grown = false;
					for (lo, hi) in above.iter().filter_map(|b| b.extent(atoms)) {
						if lo <= region.1 && hi >= region.0 && (lo < region.0 || hi > region.1) {
							region = (region.0.min(lo), region.1.max(hi));
							grown = true;
						}
					}
					if !grown {
						break;
					}
				}
				regions.push(region);
			}
		}
	}
	regions.sort();
	let mut merged: Vec<(usize, usize)> = Vec::new();
	for r in regions {
		match merged.last_mut() {
			Some(last) if r.0 <= last.1 + 1 => last.1 = last.1.max(r.1),
			_ => merged.push(r),
		}
	}
	merged
}

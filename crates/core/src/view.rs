use serde::{Deserialize, Serialize};

use crate::{
	atoms::AtomId,
	document::{Area, Ctx, Document, Refusal},
	format::{Dressed, NamedStyle, Styled, StyledBy, dressed, formatted, showing},
	layer::{Content, Kind, LayerId, RevertRecord},
	prose::{LINE, PARAGRAPH, breaks, to_plain},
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
	/// The formatting that shows.
	pub styled: Vec<Styled>,
	/// What layers whose markings are shown format.
	pub styled_by: Vec<StyledBy>,
	/// How the whole document looks, where that isn't left to the author's default.
	pub style: Vec<Setting>,
	/// The styles the author defined, and what comes of them and other formatting.
	pub styles: Vec<NamedStyle>,
	pub dressed: Vec<Dressed>,
	pub can_undo: bool,
	pub can_redo: bool,
}

/// A setting of the document's style.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct Setting {
	pub setting: String,
	pub value: String,
}

impl<K: AsRef<str>, V: AsRef<str>> From<(K, V)> for Setting {
	fn from((setting, value): (K, V)) -> Self {
		Self {
			setting: setting.as_ref().to_owned(),
			value: value.as_ref().to_owned(),
		}
	}
}

/// The text as it's exported, with its formatting. Offsets count characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
	pub text: String,
	/// The formatting of paragraphs.
	pub paragraphs: Vec<Styled>,
	pub dressed: Vec<Dressed>,
	pub styles: Vec<NamedStyle>,
}

/// A range of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct Span {
	pub from: usize,
	pub to: usize,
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
	/// How many places it formats.
	pub formatted: usize,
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
		self.projected(false)
	}

	/// The view, where `marked` shows the markings of every layer.
	pub(crate) fn projected(&self, marked: bool) -> View {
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

		let offset = |a: AtomId| {
			let i = self.atoms.index(a);
			present[i].then(|| offset_before[i])
		};
		let mut styled_by = Vec::new();
		let mut marks = Vec::new();
		let mut boundaries = Vec::new();
		let mut layers = Vec::new();
		let active = ctx.active();
		for (i, layer) in ctx.layers.iter().enumerate() {
			let shown = marked || ctx.shown[i];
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
			let formatted = formatted(layer, &offset);
			let places = formatted.len();
			if shown {
				styled_by.extend(formatted.into_iter().map(|styled| StyledBy {
					layer: layer.id,
					styled,
				}));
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
				formatted: places,
			});
		}

		let editable = self.is_editable();
		let active = self.active_layer().map(|l| self.layer(l));
		let styled = showing(&ctx, &offset);
		let styles = self.named_styles();
		let style = self.style.iter().map(Setting::from);
		View {
			text,
			editable,
			hidden,
			marks,
			boundaries,
			layers,
			dressed: dressed(&styled, &styles),
			styled,
			styled_by,
			style: style.collect(),
			styles,
			can_undo: editable && active.is_some_and(|l| !l.finished && l.done > 0),
			can_redo: editable && active.is_some_and(|l| !l.finished && l.done < l.history.len()),
		}
	}

	/// The active branch's projection as plain text.
	// spec: DOC#export
	pub fn export(&self) -> Result<String, Refusal> {
		self.export_without(&[])
	}

	/// The same without the text that classification layers cover.
	pub fn export_without(&self, layers: &[LayerId]) -> Result<String, Refusal> {
		Ok(to_plain(&self.written(layers)?.text))
	}

	/// The active branch's projection with its formatting, without the text that some
	/// classification layers cover.
	// spec: DOC#export
	pub fn written(&self, without: &[LayerId]) -> Result<Written, Refusal> {
		let view = self.view();
		if !view.hidden.is_empty() {
			return Err(Refusal::PartlyComputable);
		}
		let chars: Vec<char> = view.text.chars().collect();
		let mut covered = self.covered(without).into_iter().peekable();
		let mut kept: Vec<usize> = Vec::with_capacity(chars.len());
		for i in 0..chars.len() {
			while covered.next_if(|s| s.to <= i).is_some() {}
			if covered.peek().is_none_or(|s| i < s.from) {
				kept.push(i);
			}
		}

		let place = |at: usize| kept.partition_point(|&i| i < at);
		let parts = view.styled.iter().filter(|s| !s.paragraph);
		let parts = parts.map(|s| Styled {
			from: place(s.from),
			to: place(s.to),
			..s.clone()
		});
		let parts: Vec<Styled> = parts.filter(|s| s.from < s.to).collect();

		// A paragraph is formatted as the one its text was in, as another's break may start it now.
		let mut starts = vec![0];
		starts.extend((1..=chars.len()).filter(|&i| chars[i - 1] == PARAGRAPH));
		let mut paragraphs = Vec::new();
		for n in 0..=kept.len() {
			if n > 0 && chars[kept[n - 1]] != PARAGRAPH {
				continue;
			}
			let within = kept.get(n).filter(|&&i| chars[i] != PARAGRAPH);
			let within = within
				.copied()
				.unwrap_or_else(|| n.checked_sub(1).map_or(0, |b| kept[b] + 1));
			let start = starts[starts.partition_point(|&s| s <= within) - 1];
			let formats = view
				.styled
				.iter()
				.filter(|s| s.paragraph && s.from == start);
			paragraphs.extend(formats.map(|s| Styled {
				from: n,
				to: n,
				..s.clone()
			}));
		}
		Ok(Written {
			text: kept.iter().map(|&i| chars[i]).collect(),
			paragraphs,
			dressed: dressed(&parts, &view.styles),
			styles: view.styles,
		})
	}

	/// What to hide of the text to hide what classification layers cover, in order and apart:
	/// with it goes the space or empty line that would be left over.
	// spec: LST#hiding-classified-text
	pub fn covered(&self, layers: &[LayerId]) -> Vec<Span> {
		let ctx = self.ctx(false);
		let view = self.view();
		let chars: Vec<char> = view.text.chars().collect();
		let shown = ctx.visible_indices();
		let mut covered = vec![false; chars.len()];
		for (i, layer) in ctx.layers.iter().enumerate() {
			if !layers.contains(&layer.id) {
				continue;
			}
			let mut cover = |atoms: &[AtomId]| {
				for &a in atoms {
					if let Ok(at) = shown.binary_search(&self.atoms.index(a)) {
						// Nothing is hidden while the text and the atoms differ.
						if view.hidden.is_empty() {
							covered[at] = true;
						}
					}
				}
			};
			match &layer.content {
				Content::Transformation { .. } => {}
				Content::Fixed { .. } => ctx.areas(i).iter().for_each(|a| cover(&a.input)),
				Content::Floating { .. } => {
					ctx.floating_areas(i)
						.iter()
						.for_each(|(_, atoms)| cover(atoms));
				}
			}
		}

		let blank = |i: usize| chars[i].is_whitespace() && !breaks(chars[i]);
		let mut spans: Vec<Span> = Vec::new();
		let mut i = 0;
		while i < chars.len() {
			if !covered[i] {
				i += 1;
				continue;
			}
			let mut from = i;
			let mut to = i;
			// Passages with only space between them are hidden as one.
			loop {
				while to < chars.len() && covered[to] {
					to += 1;
				}
				let mut next = to;
				while next < chars.len() && blank(next) && !covered[next] {
					next += 1;
				}
				if next < chars.len() && next > to && covered[next] {
					to = next;
				} else {
					break;
				}
			}
			let floor = spans.last().map_or(0, |s| s.to);
			if from == floor || chars[from - 1].is_whitespace() {
				while to < chars.len() && blank(to) {
					to += 1;
				}
			}
			if to == chars.len() || breaks(chars[to]) {
				while from > floor && blank(from - 1) {
					from -= 1;
				}
			}
			// A line that is all hidden goes with the break before it if what ends it is the
			// paragraph, which stays.
			if from > floor && chars[from - 1] == LINE && chars.get(to) == Some(&PARAGRAPH) {
				from -= 1;
			} else if from == floor || breaks(chars[from - 1]) {
				while to < chars.len() && breaks(chars[to]) {
					to += 1;
				}
				while to == chars.len() && from > floor && breaks(chars[from - 1]) {
					from -= 1;
				}
			}
			spans.push(Span { from, to });
			i = to;
		}
		spans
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

#[cfg(test)]
mod tests {
	use super::*;

	// spec: LST#hiding-classified-text
	#[test]
	fn hidden_text_takes_the_space_it_would_leave_with_it() {
		for (written, left) in [
			("One. [Two.] Three.", "One. Three."),
			("[One.] Two.", "Two."),
			("One. [Two.]", "One."),
			("One. [Two.] [Three.] Four.", "One. Four."),
			("One.\n[Two.]\nThree.", "One.\nThree."),
			("One.\n\n[Two.]\n\nThree.", "One.\n\nThree."),
			("One.\n\n[Two.]", "One."),
			("One. [Two.]\nThree.", "One.\nThree."),
			("One.\u{2028}[Two.]\u{2028}Three.", "One.\u{2028}Three."),
			("One.\u{2028}[Two.]\nThree.", "One.\nThree."),
			("One.\n[Two.]\u{2028}Three.", "One.\nThree."),
			("One.\u{2028}[Two.]", "One."),
			("One[, two], three", "One, three"),
			("[One.]", ""),
			("É [né] 𝄞.", "É 𝄞."),
		] {
			for floating in [true, false] {
				let mut doc = Document::new();
				let text: String = written.chars().filter(|c| !"[]".contains(*c)).collect();
				doc.type_change(0, 0, &text, 0, None).expect("typed");
				doc.start_layer(Kind::Classification, floating, None, 0)
					.expect("started");
				let layer = doc.view().layers[1].id;
				let mut at = 0;
				let mut from = 0;
				for c in written.chars() {
					match c {
						'[' => from = at,
						']' => {
							doc.declare_area(from, at, Some(layer), None, 0)
								.expect("declared");
						}
						_ => at += 1,
					}
				}
				assert_eq!(
					doc.export_without(&[layer]),
					Ok(to_plain(left)),
					"{written}"
				);
				assert_eq!(doc.export_without(&[]), Ok(to_plain(&text)));
				assert_eq!(doc.export(), Ok(to_plain(&text)));
			}
		}
	}
}

use serde::{Deserialize, Serialize};

use crate::{
	atoms::AtomId,
	document::{Document, Refusal, State},
	layer::{Bounds, Content, Edit, FloatingChange, Kind, Layer, LayerId, RevertRecord},
};

/// Which side of a floating classification boundary at the cursor an insertion goes: before it or
/// after it, in text order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[serde(rename_all = "camelCase")]
pub enum Side {
	Before,
	After,
}

/// A floating area's position in the text before an edit, to decide where the edit's inserted
/// text falls.
struct FloatingBefore {
	layer: LayerId,
	area: usize,
	shown: bool,
	from: usize,
	to: usize,
}

/// Which floating areas that cover some of what a change replaces take in what it puts in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Joins {
	Any,
	/// Those that cover all of what it replaces.
	Whole,
	/// Those that cover more than that on both sides.
	Around,
}

enum Want {
	Keep,
	Inside,
	Outside {
		start: bool,
	},
	/// Outside, whichever of what it covers there might be again is on either side.
	Around,
	Remove,
}

impl Document {
	pub(crate) fn require_editable(&self) -> Result<(), Refusal> {
		if self.is_editable() {
			Ok(())
		} else {
			Err(Refusal::NotEditable)
		}
	}

	pub(crate) fn active_transformation(&self) -> Result<LayerId, Refusal> {
		self.active_layer()
			.filter(|&l| self.layer(l).content.kind() == Kind::Transformation)
			.ok_or(Refusal::NeedsTransformationLayer)
	}

	// spec: EDT#new-layers
	pub(crate) fn new_layer(
		&mut self,
		kind: Kind,
		floating: bool,
		name: Option<String>,
		at: u64,
	) -> Result<LayerId, Refusal> {
		if floating && kind != Kind::Classification {
			return Err(Refusal::WrongKind);
		}
		let id = self.add_layer(|id| Layer::new(id, kind, floating, name, at));
		// spec: STK#stack
		let top = self
			.stack()
			.iter()
			.position(|&l| self.layer(l).content.is_floating())
			.unwrap_or(self.stack().len());
		let branch = self.active_branch_mut();
		if floating {
			branch.stack.push(id);
		} else {
			branch.stack.insert(top, id);
		}
		branch.states.insert(id, State::initial(kind));
		Ok(id)
	}

	// spec: LST#changing-states
	pub(crate) fn set_state(
		&mut self,
		layer: LayerId,
		applied: bool,
		shown: bool,
	) -> Result<(), Refusal> {
		if !self.stack().contains(&layer) {
			return Err(Refusal::NoSuchLayer);
		}
		if !applied && self.layer(layer).content.kind() == Kind::Classification {
			return Err(Refusal::WrongKind);
		}
		let Some(state) = self.active_branch_mut().states.get_mut(&layer) else {
			return Err(Refusal::NoSuchLayer);
		};
		if state.applied && !applied {
			state.shown_before = state.shown;
		}
		state.applied = applied;
		state.shown = shown;
		Ok(())
	}

	// spec: EDT#new-layers
	pub(crate) fn rename(&mut self, layer: LayerId, name: Option<String>) -> Result<(), Refusal> {
		if !self.stack().contains(&layer) {
			return Err(Refusal::NoSuchLayer);
		}
		self.layer_mut(layer).name = name;
		Ok(())
	}

	// spec: LST#previews
	pub(crate) fn leave_preview(&mut self) -> Result<(), Refusal> {
		let mut any = false;
		for state in self.active_branch_mut().states.values_mut() {
			if !state.applied {
				state.applied = true;
				state.shown = state.shown_before;
				any = true;
			}
		}
		if any {
			Ok(())
		} else {
			Err(Refusal::NothingUnapplied)
		}
	}

	/// Replaces the projected range `from..to` with `text` in the active layer.
	// spec: EDT#typing
	pub(crate) fn replace(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		at: u64,
		side: Option<Side>,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		let active = self.active_transformation()?;
		self.replace_in(active, from, to, text, at, side, Joins::Any, false)
	}

	/// The same over text that is classified in part.
	// spec: EDT#typing
	pub(crate) fn overwrite(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		at: u64,
		side: Option<Side>,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		let active = self.active_transformation()?;
		self.replace_in(active, from, to, text, at, side, Joins::Whole, false)
	}

	/// The same with text that is classified apart from what it replaces.
	// spec: EDT#copying-and-pasting
	pub(crate) fn put(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		at: u64,
		side: Option<Side>,
		dressed: bool,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		let active = self.active_transformation()?;
		self.replace_in(active, from, to, text, at, side, Joins::Around, dressed)
	}

	/// The same in a layer the editor finished, wherever it is in the stack.
	// spec: STK#active-layer
	pub(crate) fn extend(
		&mut self,
		layer: LayerId,
		from: usize,
		to: usize,
		text: &str,
		at: u64,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		if !self.stack().contains(&layer) {
			return Err(Refusal::NoSuchLayer);
		}
		if !self.layer(layer).finished {
			return Err(Refusal::NotActive);
		}
		self.replace_in(layer, from, to, text, at, None, Joins::Whole, false)
	}

	#[expect(
		clippy::too_many_arguments,
		reason = "each says something else of the change"
	)]
	fn replace_in(
		&mut self,
		target: LayerId,
		from: usize,
		to: usize,
		text: &str,
		at: u64,
		side: Option<Side>,
		joins: Joins,
		dressed: bool,
	) -> Result<(), Refusal> {
		let ctx = self.ctx(true);
		let t = ctx.index_of(target).expect("in the stack");
		let visible = ctx.visible_indices();
		if from > to || to > visible.len() {
			return Err(Refusal::OutOfRange);
		}
		if from == to && text.is_empty() {
			return Err(Refusal::Empty);
		}

		let mut floating = Vec::new();
		for i in (0..ctx.layers.len()).filter(|&i| ctx.floating(i)) {
			for (k, (b, _)) in ctx.floating_areas(i).iter().enumerate() {
				let (s, e) = (self.atoms.index(b.start), self.atoms.index(b.end));
				floating.push(FloatingBefore {
					layer: ctx.layers[i].id,
					area: k,
					shown: ctx.shown[i],
					from: visible.partition_point(|&g| g < s),
					to: visible.partition_point(|&g| g <= e),
				});
			}
		}

		let mut removed = Vec::new();
		let mut killed = Vec::new();
		for &g in &visible[from..to] {
			let a = self.atoms.at(g);
			// Nothing above may depend on what goes.
			if ctx.creator(a).is_some_and(|c| c > t)
				|| ctx.layers[t + 1..].iter().any(|l| l.content.marks(a))
			{
				return Err(Refusal::NotActive);
			}
			if ctx.creator(a) == Some(t) {
				killed.push(a);
			} else {
				removed.push(a);
			}
		}
		// A replacement's output goes right after its input. Inserted text goes after every atom
		// no longer in the text at that point, so it lands after what lower layers removed there.
		let alike = self.alike(&visible, from, to);
		let slot = if from < to {
			visible[to - 1] + 1
		} else {
			visible.get(to).copied().unwrap_or(self.atoms.len())
		};
		drop(ctx);

		let created = self.atoms.insert(slot, text);
		if let Some(alike) = alike.filter(|_| !dressed) {
			self.join(&created, alike, false);
		}
		let floating = self.adjust_floating(&floating, from, to, slot, &created, side, joins);
		let edit = Edit {
			removed,
			killed,
			created,
			floating,
			..Edit::new(at)
		};
		let layer = self.layer_mut(target);
		apply_edit(&mut layer.content, &edit, true);
		layer.push_edit(edit);
		Ok(())
	}

	/// Keeps floating classification areas on the text they mark across an edit beneath them.
	// spec: STK#floating-classification-layers
	#[expect(
		clippy::too_many_arguments,
		reason = "each says something else of the change"
	)]
	fn adjust_floating(
		&mut self,
		before: &[FloatingBefore],
		from: usize,
		to: usize,
		slot: usize,
		created: &[AtomId],
		side: Option<Side>,
		joins: Joins,
	) -> Vec<FloatingChange> {
		let k = created.len();
		let mut changes: Vec<FloatingChange> = Vec::new();
		let mut gone: Vec<(LayerId, usize)> = Vec::new();
		let mut split: Vec<(LayerId, Bounds)> = Vec::new();
		for f in before {
			let overlaps = from < f.to && to > f.from;
			// spec: STK#floating-classification-layers
			let want = if k > 0 && f.from == f.to {
				Want::Around
			} else if overlaps {
				let all = f.from >= from && f.to <= to;
				let whole = f.from <= from && f.to >= to;
				let apart = match joins {
					Joins::Any => false,
					Joins::Whole => !whole,
					Joins::Around => true,
				};
				match (k, all) {
					(0, true) => Want::Remove,
					(0, false) => Want::Keep,
					// spec: EDT#copying-and-pasting
					(_, true) if apart => Want::Remove,
					_ if apart && f.from >= from => Want::Outside { start: true },
					_ if apart && f.to <= to => Want::Outside { start: false },
					_ => Want::Inside,
				}
			} else if k == 0 {
				Want::Keep
			// spec: EDT#cursor-at-a-floating-boundary
			} else if to == f.from {
				if f.shown && from == to && side == Some(Side::After) {
					Want::Inside
				} else {
					Want::Outside { start: true }
				}
			} else if from == f.to {
				if f.shown && from == to && side == Some(Side::Before) {
					Want::Inside
				} else {
					Want::Outside { start: false }
				}
			} else {
				Want::Keep
			};
			match want {
				Want::Keep => continue,
				Want::Remove => {
					gone.push((f.layer, f.area));
					if !changes.iter().any(|c| c.layer == f.layer) {
						let Content::Floating { areas } = &self.layer(f.layer).content else {
							unreachable!("floating layer")
						};
						changes.push(FloatingChange {
							layer: f.layer,
							before: areas.clone(),
							after: areas.clone(),
						});
					}
					continue;
				}
				_ => {}
			}

			let change = match changes.iter().position(|c| c.layer == f.layer) {
				Some(c) => &mut changes[c],
				None => {
					let Content::Floating { areas } = &self.layer(f.layer).content else {
						unreachable!("floating layer")
					};
					changes.push(FloatingChange {
						layer: f.layer,
						before: areas.clone(),
						after: areas.clone(),
					});
					changes.last_mut().expect("just pushed")
				}
			};
			let b = &mut change.after[f.area];
			let (s, e) = (self.atoms.index(b.start), self.atoms.index(b.end));
			let inside = s < slot && e >= slot + k;
			match want {
				Want::Inside if s >= slot + k => b.start = created[0],
				Want::Inside if e < slot => b.end = created[k - 1],
				Want::Outside { start: true } if inside => b.start = self.atoms.at(slot + k),
				Want::Outside { start: false } if inside => b.end = self.atoms.at(slot - 1),
				Want::Around if inside => {
					let start = self.atoms.at(slot + k);
					split.push((f.layer, Bounds { start, ..*b }));
					b.end = self.atoms.at(slot - 1);
				}
				_ => {}
			}
		}
		for change in &mut changes {
			let mut k = 0;
			change.after.retain(|_| {
				k += 1;
				!gone.contains(&(change.layer, k - 1))
			});
			let split = split.iter().filter(|(layer, _)| *layer == change.layer);
			change.after.extend(split.map(|(_, bounds)| *bounds));
			let all = std::mem::take(&mut change.after);
			change.after = all
				.into_iter()
				.fold(Vec::new(), |others, b| self.joined(b, others));
			change.after.sort_by_key(|b| self.atoms.index(b.start));
			let Content::Floating { areas } = &mut self.layer_mut(change.layer).content else {
				unreachable!("floating layer")
			};
			*areas = change.after.clone();
		}
		changes.retain(|c| c.before != c.after);
		changes
	}

	/// Areas with another among them, made one with those it overlaps.
	// spec: LYR#merging-within-a-layer
	fn joined(&self, mut area: Bounds, mut others: Vec<Bounds>) -> Vec<Bounds> {
		let index = |a: AtomId| self.atoms.index(a);
		loop {
			let before = others.len();
			others.retain(|b| {
				if index(b.end) < index(area.start) || index(area.end) < index(b.start) {
					return true;
				}
				if index(b.start) < index(area.start) {
					area.start = b.start;
				}
				if index(b.end) > index(area.end) {
					area.end = b.end;
				}
				false
			});
			if others.len() == before {
				others.push(area);
				return others;
			}
		}
	}

	// spec: EDT#declaring-areas
	pub(crate) fn declare(
		&mut self,
		from: usize,
		to: usize,
		layer: Option<LayerId>,
		output: Option<&str>,
		at: u64,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		if from >= to {
			return Err(Refusal::Empty);
		}
		let target = layer
			.or(self.active_layer())
			.ok_or(Refusal::NeedsTransformationLayer)?;
		let ctx = self.ctx(true);
		let i = ctx.index_of(target).ok_or(Refusal::NoSuchLayer)?;
		let visible = ctx.visible_indices();
		if to > visible.len() {
			return Err(Refusal::OutOfRange);
		}
		let atoms: Vec<AtomId> = visible[from..to]
			.iter()
			.map(|&g| self.atoms.at(g))
			.collect();
		let floating = ctx.floating(i);
		// spec: STK#active-layer
		if !floating && ctx.active() != Some(i) {
			return Err(Refusal::NotActive);
		}
		match &self.layer(target).content {
			Content::Transformation { .. } => {
				drop(ctx);
				let output = output.ok_or(Refusal::WrongKind)?;
				self.overwrite(from, to, output, at, None)
			}
			Content::Fixed { marked } => {
				if output.is_some() {
					return Err(Refusal::WrongKind);
				}
				let removed: Vec<AtomId> =
					atoms.into_iter().filter(|a| !marked.contains(a)).collect();
				drop(ctx);
				if removed.is_empty() {
					return Err(Refusal::Empty);
				}
				let edit = Edit {
					removed,
					..Edit::new(at)
				};
				let layer = self.layer_mut(target);
				apply_edit(&mut layer.content, &edit, true);
				layer.push_edit(edit);
				Ok(())
			}
			Content::Floating { areas } => {
				if output.is_some() {
					return Err(Refusal::WrongKind);
				}
				let mut start = atoms[0];
				let mut end = atoms[atoms.len() - 1];
				let mut kept = Vec::new();
				// spec: LYR#merging-within-a-layer
				for (b, covered) in ctx.floating_areas(i) {
					let first = covered.first().map(|a| self.atoms.index(*a));
					let last = covered.last().map(|a| self.atoms.index(*a));
					let span = first.zip(last).map(|(f, l)| {
						(
							visible.partition_point(|&g| g < f),
							visible.partition_point(|&g| g <= l),
						)
					});
					match span {
						Some((f, t)) if f <= to && t >= from => {
							if self.atoms.index(b.start) < self.atoms.index(start) {
								start = b.start;
							}
							if self.atoms.index(b.end) > self.atoms.index(end) {
								end = b.end;
							}
						}
						_ => kept.push(b),
					}
				}
				let before = areas.clone();
				drop(ctx);
				// Those that mark nothing now may again, so they can't be left inside it either.
				let mut kept = self.joined(Bounds { start, end }, kept);
				kept.sort_by_key(|b| self.atoms.index(b.start));
				let edit = Edit {
					floating: vec![FloatingChange {
						layer: target,
						before,
						after: kept.clone(),
					}],
					..Edit::new(at)
				};
				let layer = self.layer_mut(target);
				layer.content = Content::Floating { areas: kept };
				layer.push_edit(edit);
				Ok(())
			}
		}
	}

	/// Takes a range of the text out of a classification layer, or the areas at an offset.
	// spec: EDT#unclassifying
	pub(crate) fn unclassify(
		&mut self,
		from: usize,
		to: usize,
		target: LayerId,
		at: u64,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		let ctx = self.ctx(true);
		let i = ctx.index_of(target).ok_or(Refusal::NoSuchLayer)?;
		let visible = ctx.visible_indices();
		if from > to || to > visible.len() {
			return Err(Refusal::OutOfRange);
		}
		let offset = |a: &AtomId| {
			let g = self.atoms.index(*a);
			visible.partition_point(|&v| v < g)
		};
		let taken = |first: usize, last: usize| {
			if from < to {
				(from.max(first), to.min(last))
			} else if (first..=last).contains(&from) {
				(first, last)
			} else {
				(last, last)
			}
		};
		match &self.layer(target).content {
			Content::Transformation { .. } => Err(Refusal::WrongKind),
			Content::Fixed { marked } => {
				// spec: STK#active-layer
				if ctx.active() != Some(i) {
					return Err(Refusal::NotActive);
				}
				let mut killed = Vec::new();
				for area in ctx.areas(i) {
					let offsets: Vec<usize> = area.input.iter().map(offset).collect();
					let (first, last) = (offsets[0], offsets[offsets.len() - 1] + 1);
					let (start, end) = taken(first, last);
					let atoms = visible.get(start..end).unwrap_or_default().iter();
					let atoms = atoms.map(|&g| self.atoms.at(g));
					killed.extend(atoms.filter(|a| marked.contains(a)));
				}
				if killed.is_empty() {
					return Err(Refusal::Empty);
				}
				drop(ctx);
				let edit = Edit {
					killed,
					..Edit::new(at)
				};
				let layer = self.layer_mut(target);
				apply_edit(&mut layer.content, &edit, true);
				layer.push_edit(edit);
				Ok(())
			}
			Content::Floating { areas } => {
				let before = areas.clone();
				let mut after = Vec::new();
				for (b, covered) in ctx.floating_areas(i) {
					let ends = covered.first().zip(covered.last());
					let Some((first, last)) = ends.map(|(f, l)| (offset(f), offset(l) + 1)) else {
						after.push(b);
						continue;
					};
					let (start, end) = taken(first, last);
					if start >= end {
						after.push(b);
						continue;
					}
					if first < start {
						let end = self.atoms.at(visible[start - 1]);
						after.push(Bounds { end, ..b });
					}
					if end < last {
						let start = self.atoms.at(visible[end]);
						after.push(Bounds { start, ..b });
					}
				}
				if after == before {
					return Err(Refusal::Empty);
				}
				drop(ctx);
				let active = self.active_transformation()?;
				self.layer_mut(target).content = Content::Floating {
					areas: after.clone(),
				};
				// spec: EDT#undo-and-redo
				self.layer_mut(active).push_edit(Edit {
					floating: vec![FloatingChange {
						layer: target,
						before,
						after,
					}],
					..Edit::new(at)
				});
				Ok(())
			}
		}
	}

	// spec: REV#reverts
	pub(crate) fn revert(&mut self, layer: LayerId, area: usize, at: u64) -> Result<(), Refusal> {
		self.require_editable()?;
		let active = self.active_transformation()?;
		let ctx = self.ctx(true);
		let n = ctx.layers.len();
		let l = ctx.index_of(layer).ok_or(Refusal::NoSuchLayer)?;
		if ctx.kind(l) != Kind::Transformation {
			return Err(Refusal::WrongKind);
		}
		let t = ctx.active().expect("active layer");
		let areas = ctx.areas(l);
		let reverted = areas.get(area).ok_or(Refusal::NoSuchArea)?;
		let fixed_above: Vec<usize> = (l + 1..n).filter(|&m| !ctx.floating(m)).collect();

		let free_output: Vec<AtomId> = reverted
			.output
			.iter()
			.copied()
			.filter(|&x| {
				ctx.remover(x).is_none()
					&& !fixed_above.iter().any(|&m| ctx.layers[m].content.marks(x))
			})
			.collect();
		let block = reverted.input_block(&self.atoms);
		let input_free = block.is_some_and(|block| {
			!fixed_above
				.iter()
				.flat_map(|&m| ctx.areas(m))
				.any(|b| ctx.spans_across(&b, block))
		});
		if free_output.is_empty() && !input_free {
			return Err(Refusal::NothingToRevert);
		}

		let mut removed = Vec::new();
		let mut killed = Vec::new();
		for &x in &free_output {
			if ctx.creator(x) == Some(t) {
				killed.push(x);
			} else {
				removed.push(x);
			}
		}
		let slot = match (reverted.output.first(), block) {
			(Some(&first), _) => self.atoms.index(first),
			(None, Some((_, hi))) => hi + 1,
			(None, None) => unreachable!("area not empty"),
		};
		let originals = if input_free {
			reverted.input.clone()
		} else {
			Vec::new()
		};
		let restored = self.atoms.text(originals.iter().copied());
		let record = RevertRecord {
			layer,
			area,
			input: self.atoms.text(reverted.input.iter().copied()),
			output: self.atoms.text(reverted.output.iter().copied()),
		};
		drop(ctx);

		let created = self.atoms.insert(slot, &restored);
		for (&new, &old) in created.iter().zip(&originals) {
			self.join(&[new], old, false);
			self.join(&[new], old, true);
		}
		let edit = Edit {
			removed,
			killed,
			created,
			revert: Some(record),
			..Edit::new(at)
		};
		let layer = self.layer_mut(active);
		apply_edit(&mut layer.content, &edit, true);
		layer.push_edit(edit);
		Ok(())
	}

	// spec: EDT#undo-and-redo
	pub(crate) fn undo(&mut self) -> Result<(), Refusal> {
		self.step(false)
	}

	pub(crate) fn redo(&mut self) -> Result<(), Refusal> {
		self.step(true)
	}

	fn step(&mut self, forward: bool) -> Result<(), Refusal> {
		self.require_editable()?;
		let active = self.active_layer().ok_or(Refusal::NothingToUndo)?;
		let layer = self.layer(active);
		if layer.finished {
			return Err(if forward {
				Refusal::NothingToRedo
			} else {
				Refusal::NothingToUndo
			});
		}
		let edit = if forward {
			layer
				.history
				.get(layer.done)
				.ok_or(Refusal::NothingToRedo)?
		} else {
			layer
				.done
				.checked_sub(1)
				.map(|i| &layer.history[i])
				.ok_or(Refusal::NothingToUndo)?
		}
		.clone();
		let layer = self.layer_mut(active);
		apply_edit(&mut layer.content, &edit, forward);
		layer.step_formats(&edit, forward);
		if forward {
			layer.done += 1;
		} else {
			layer.done -= 1;
		}
		for change in &edit.floating {
			if !self.stack().contains(&change.layer) {
				continue;
			}
			let (from, to) = if forward {
				(&change.before, &change.after)
			} else {
				(&change.after, &change.before)
			};
			let Content::Floating { areas } = &self.layer(change.layer).content else {
				continue;
			};
			let gone = |b: &Bounds| from.contains(b) && !to.contains(b);
			// What was classified over since is part of something else now.
			if !from.iter().all(|b| !gone(b) || areas.contains(b)) {
				continue;
			}
			// spec: EDT#undo-and-redo
			let mut restored: Vec<Bounds> = areas.iter().copied().filter(|b| !gone(b)).collect();
			for b in to.iter().filter(|b| !from.contains(b)) {
				let (back, joined) = restored.into_iter().partition(|r| r != b && to.contains(r));
				restored = back;
				restored.extend(self.joined(*b, joined));
			}
			restored.sort_by_key(|b| self.atoms.index(b.start));
			self.layer_mut(change.layer).content = Content::Floating { areas: restored };
		}
		Ok(())
	}
}

fn apply_edit(content: &mut Content, edit: &Edit, forward: bool) {
	match content {
		Content::Transformation { removed, created } => {
			if forward {
				removed.extend(&edit.removed);
				for a in &edit.killed {
					created.remove(a);
				}
				created.extend(&edit.created);
			} else {
				for a in &edit.removed {
					removed.remove(a);
				}
				for a in &edit.created {
					created.remove(a);
				}
				created.extend(&edit.killed);
			}
		}
		Content::Fixed { marked } => {
			if forward {
				marked.extend(&edit.removed);
				for a in &edit.killed {
					marked.remove(a);
				}
			} else {
				for a in &edit.removed {
					marked.remove(a);
				}
				marked.extend(&edit.killed);
			}
		}
		Content::Floating { .. } => {}
	}
}

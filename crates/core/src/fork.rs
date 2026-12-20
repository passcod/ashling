use std::collections::{BTreeMap, HashSet};

use crate::{
	atoms::AtomId,
	document::{Area, Branch, BranchId, Ctx, Document, ForkOrigin, Refusal, State},
	layer::LayerId,
};

impl Document {
	/// Forks the active branch without its unapplied layers, replaying the layers above them.
	// spec: BRN#forking
	pub(crate) fn fork(&mut self) -> Result<BranchId, Refusal> {
		let ctx = self.ctx(true);
		let branch = self.active_branch();
		let n = ctx.layers.len();
		let unapplied: Vec<usize> = (0..n)
			.filter(|&i| !self.state(ctx.layers[i].id).applied)
			.collect();
		let Some(&lowest) = unapplied.first() else {
			return Err(Refusal::NothingUnapplied);
		};

		// Layers below the lowest one left out are shared with the branch forked from.
		let mut stack: Vec<(LayerId, Option<LayerId>)> =
			branch.stack[..lowest].iter().map(|&l| (l, None)).collect();
		let mut left_out = Vec::new();
		let mut dropped: Vec<Area> = Vec::new();
		let mut stopped = false;
		let mut floating = Vec::new();
		for i in lowest..n {
			let id = ctx.layers[i].id;
			if ctx.floating(i) {
				// spec: BRN#forking
				floating.push(id);
			} else if stopped || unapplied.contains(&i) {
				dropped.extend(ctx.areas(i));
				left_out.push(id);
			} else if conflicts(&ctx, i, &dropped) {
				stopped = true;
				left_out.push(id);
			} else {
				stack.push((id, Some(id)));
			}
		}
		stack.extend(floating.into_iter().map(|l| (l, Some(l))));

		// spec: BRN#branches
		// The new branch's active layer is edited from now on, so it must not be shared with the
		// branch forked from.
		if let Some(top) = stack
			.iter_mut()
			.rev()
			.find(|(l, _)| !self.layer(*l).content.is_floating())
			&& top.1.is_none()
		{
			top.1 = Some(top.0);
		}
		let states = branch.states.clone();
		let from = branch.id;
		drop(ctx);

		let mut renamed = BTreeMap::new();
		let mut ids = Vec::with_capacity(stack.len());
		for (id, copy) in stack {
			match copy {
				None => ids.push(id),
				Some(original) => {
					let source = self.layer(original).clone();
					let new = self.add_layer(|new| source.copy(new));
					renamed.insert(original, new);
					ids.push(new);
				}
			}
		}
		for &new in renamed.values() {
			for edit in &mut self.layer_mut(new).history {
				for change in &mut edit.floating {
					if let Some(&l) = renamed.get(&change.layer) {
						change.layer = l;
					}
				}
			}
		}

		let new_states = ids
			.iter()
			.map(|&new| {
				let old = renamed
					.iter()
					.find(|&(_, &n)| n == new)
					.map(|(&o, _)| o)
					.unwrap_or(new);
				let shown = states.get(&old).copied().unwrap_or_default().shown;
				(
					new,
					State {
						applied: true,
						shown,
						shown_before: shown,
					},
				)
			})
			.collect();
		let id = BranchId(self.branches.len() as u32);
		self.branches.push(Branch {
			id,
			parent: Some(ForkOrigin {
				branch: from,
				left_out,
			}),
			stack: ids,
			states: new_states,
		});
		self.active = id;
		Ok(id)
	}
}

/// Whether layer `i` overlaps any of the areas left out below it, so that it can't be re-anchored
/// without them.
fn conflicts(ctx: &Ctx, i: usize, dropped: &[Area]) -> bool {
	let outputs: HashSet<AtomId> = dropped
		.iter()
		.flat_map(|d| d.output.iter().copied())
		.collect();
	ctx.areas(i).iter().any(|b| {
		b.input.iter().any(|a| outputs.contains(a))
			|| dropped
				.iter()
				.filter_map(|d| d.input_block(ctx.atoms))
				.any(|block| ctx.spans_across(b, block))
	})
}

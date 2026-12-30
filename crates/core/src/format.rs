//! Formatting: values that layers give to properties of characters and paragraphs. What the
//! properties are is no concern of this code.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::{
	atoms::AtomId,
	document::{Ctx, Document, Refusal},
	layer::{Edit, Layer, LayerId},
	op::Op,
	prose::PARAGRAPH,
	saved::runs,
};

/// A value for a property of part of the text. Offsets count characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct Styled {
	pub from: usize,
	/// The same as `from` for a paragraph, which is the one that starts there.
	pub to: usize,
	pub paragraph: bool,
	pub property: String,
	/// Empty where the property is taken away.
	pub value: String,
}

/// What a layer gives a value.
// spec: SAV#formatting
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formatting {
	pub property: String,
	pub value: String,
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub paragraph: bool,
	/// For paragraphs, the breaks that start them.
	#[serde(with = "runs")]
	pub atoms: BTreeSet<AtomId>,
	/// Whether the first paragraph, which no break starts, is one of them.
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub start: bool,
}

/// A change to a layer's formatting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reformatting {
	pub property: String,
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub paragraph: bool,
	pub from: Option<String>,
	pub to: Option<String>,
	#[serde(with = "runs")]
	pub atoms: Vec<AtomId>,
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub start: bool,
}

/// What can be formatted: a character, or for paragraphs the break before it if there is one.
type Target = Option<AtomId>;

/// The values that layers give each property, the topmost first to count.
type Resolved<'a> = BTreeMap<(bool, &'a str), HashMap<Target, &'a str>>;

impl Layer {
	fn reformat(&mut self, change: &Reformatting, forward: bool) {
		let value = if forward { &change.to } else { &change.from };
		let same =
			|f: &Formatting| f.property == change.property && f.paragraph == change.paragraph;
		for f in self.formats.iter_mut().filter(|f| same(f)) {
			for a in &change.atoms {
				f.atoms.remove(a);
			}
			f.start &= !change.start;
		}
		if let Some(value) = value {
			let known = self
				.formats
				.iter_mut()
				.position(|f| same(f) && f.value == *value);
			let i = known.unwrap_or_else(|| {
				self.formats.push(Formatting {
					property: change.property.clone(),
					value: value.clone(),
					paragraph: change.paragraph,
					atoms: BTreeSet::new(),
					start: false,
				});
				self.formats.len() - 1
			});
			self.formats[i].atoms.extend(&change.atoms);
			self.formats[i].start |= change.start;
		}
		self.formats.retain(|f| f.start || !f.atoms.is_empty());
	}

	/// Does over or undoes what an edit did to the formatting.
	pub(crate) fn step_formats(&mut self, edit: &Edit, forward: bool) {
		if forward {
			edit.formatted.iter().for_each(|c| self.reformat(c, true));
		} else {
			let changes = edit.formatted.iter().rev();
			changes.for_each(|c| self.reformat(c, false));
		}
	}
}

fn resolved<'a>(layers: impl Iterator<Item = &'a Layer>) -> Resolved<'a> {
	let mut found = Resolved::new();
	for f in layers.flat_map(|l| &l.formats) {
		let values = found.entry((f.paragraph, &f.property)).or_default();
		values.extend(f.atoms.iter().map(|&a| (Some(a), &*f.value)));
		if f.start {
			values.insert(None, &f.value);
		}
	}
	found
}

/// Where formatted things are in the text shown, given the offset of each atom in it.
fn placed(
	(paragraph, property): (bool, &str),
	values: impl IntoIterator<Item = (Target, String)>,
	offset: &impl Fn(AtomId) -> Option<usize>,
) -> Vec<Styled> {
	let mut at: Vec<(usize, String)> = values
		.into_iter()
		.filter_map(|(target, value)| {
			let at = match target {
				Some(a) => offset(a)? + usize::from(paragraph),
				None => 0,
			};
			Some((at, value))
		})
		.collect();
	at.sort();
	let mut spans: Vec<Styled> = Vec::new();
	for (from, value) in at {
		match spans.last_mut() {
			Some(last) if !paragraph && last.to == from && last.value == value => last.to += 1,
			_ => spans.push(Styled {
				from,
				to: from + usize::from(!paragraph),
				paragraph,
				property: property.to_owned(),
				value,
			}),
		}
	}
	spans
}

/// The formatting that shows, given the offset of each atom in the text shown.
// spec: FMT#formatting-and-layers
pub(crate) fn showing(ctx: &Ctx, offset: &impl Fn(AtomId) -> Option<usize>) -> Vec<Styled> {
	let applied = ctx.layers.iter().zip(&ctx.applied);
	let layers = applied.filter(|(_, on)| **on).map(|(l, _)| *l);
	let mut spans = Vec::new();
	for (key, values) in resolved(layers) {
		let given = values.into_iter().filter(|(_, v)| !v.is_empty());
		spans.extend(placed(key, given.map(|(a, v)| (a, v.to_owned())), offset));
	}
	spans
}

/// What one layer formats of the text shown, whatever comes of it.
pub(crate) fn formatted(layer: &Layer, offset: &impl Fn(AtomId) -> Option<usize>) -> Vec<Styled> {
	let mut spans = Vec::new();
	for (key, values) in resolved(std::iter::once(layer)) {
		let values = values.into_iter().map(|(a, v)| (a, v.to_owned()));
		spans.extend(placed(key, values, offset));
	}
	spans
}

impl Document {
	/// Formats new characters as another is, in every layer that formats it.
	// spec: FMT#text-put-in
	pub(crate) fn join(&mut self, created: &[AtomId], like: AtomId, paragraphs: bool) {
		for l in self.stack().to_vec() {
			for f in &mut self.layer_mut(l).formats {
				if f.paragraph == paragraphs && f.atoms.contains(&like) {
					f.atoms.extend(created);
				}
			}
		}
	}

	/// Which character of the text to format what replaces `from..to` like.
	// spec: FMT#text-put-in
	pub(crate) fn alike(&self, visible: &[usize], from: usize, to: usize) -> Option<AtomId> {
		let at = |i: usize| visible.get(i).map(|&g| self.atoms.at(g));
		if from < to {
			return at(from);
		}
		let before = from.checked_sub(1).and_then(at);
		let starts = before.is_none_or(|a| self.atoms.char(a) == PARAGRAPH);
		let after = at(from).filter(|&a| self.atoms.char(a) != PARAGRAPH);
		if starts { after.or(before) } else { before }
	}

	/// Formats a range of the text, or every paragraph it touches, in the active layer. As part of
	/// the layer's last edit if it `amend`s it.
	#[expect(
		clippy::too_many_arguments,
		reason = "each says something else of the change"
	)]
	pub(crate) fn reformat(
		&mut self,
		from: usize,
		to: usize,
		paragraph: bool,
		property: &str,
		value: &str,
		at: u64,
		amend: bool,
	) -> Result<(), Refusal> {
		self.require_editable()?;
		let active = self.active_transformation()?;
		let ctx = self.ctx(true);
		let visible = ctx.visible_indices();
		if from > to || to > visible.len() {
			return Err(Refusal::OutOfRange);
		}
		let atom = |i: usize| self.atoms.at(visible[i]);
		let breaks = |i: &usize| self.atoms.char(atom(*i)) == PARAGRAPH;
		let targets: Vec<Target> = if paragraph {
			let first = (0..from).rev().find(breaks).map(atom);
			// Up to the start of a paragraph is none of it.
			let more = (from..to.saturating_sub(1)).filter(breaks);
			std::iter::once(first)
				.chain(more.map(|i| Some(atom(i))))
				.collect()
		} else {
			(from..to).map(|i| Some(atom(i))).collect()
		};

		let t = ctx.index_of(active).expect("in the stack");
		let key = (paragraph, property);
		let beneath = resolved(ctx.layers[..t].iter().copied());
		let own = resolved(std::iter::once(ctx.layers[t]));
		let mut changes: Vec<Reformatting> = Vec::new();
		for target in targets {
			let below = beneath.get(&key).and_then(|v| v.get(&target)).copied();
			let now = own.get(&key).and_then(|v| v.get(&target)).copied();
			if now.or(below).unwrap_or_default() == value {
				continue;
			}
			let to = (below.unwrap_or_default() != value).then_some(value);
			let same = |c: &Reformatting| c.from.as_deref() == now && c.to.as_deref() == to;
			let i = changes.iter().position(same).unwrap_or_else(|| {
				changes.push(Reformatting {
					property: property.to_owned(),
					paragraph,
					from: now.map(str::to_owned),
					to: to.map(str::to_owned),
					atoms: Vec::new(),
					start: false,
				});
				changes.len() - 1
			});
			match target {
				Some(a) => changes[i].atoms.push(a),
				None => changes[i].start = true,
			}
		}
		drop((beneath, own));
		drop(ctx);
		if changes.is_empty() {
			return Err(Refusal::Empty);
		}

		let layer = self.layer_mut(active);
		for change in &changes {
			layer.reformat(change, true);
		}
		match layer.done.checked_sub(1).filter(|_| amend) {
			Some(last) => layer.history[last].formatted.extend(changes),
			None => layer.push_edit(Edit {
				formatted: changes,
				..Edit::new(at)
			}),
		}
		Ok(())
	}

	/// Formats a range of the text, or every paragraph it touches. Returns the operations to log.
	pub fn format(&mut self, styled: Styled, now: u64) -> Result<Vec<Op>, Refusal> {
		let op = styled.op(now, false);
		self.run(self.transformation_layer_first(now, true, op))
	}

	/// Formats what the last edit put in, along with it. Returns the operations to log.
	pub(crate) fn dress(&mut self, styled: Vec<Styled>, now: u64) -> Result<Vec<Op>, Refusal> {
		let mut ops = Vec::new();
		for s in styled {
			let op = s.op(now, true);
			match self.apply(&op) {
				Ok(()) => ops.push(op),
				Err(Refusal::Empty) => {}
				Err(refusal) => return Err(refusal),
			}
		}
		Ok(ops)
	}

	/// How the paragraph that starts at an offset is formatted.
	pub(crate) fn paragraph_formats(&self, start: usize) -> Vec<Styled> {
		let styled = self.view().styled.into_iter();
		styled.filter(|s| s.paragraph && s.from == start).collect()
	}

	/// What part of the text is formatted as, with offsets in it.
	// spec: FMT#text-put-in
	pub fn styled(&self, from: usize, to: usize) -> Vec<Styled> {
		let mut found = Vec::new();
		for s in self.view().styled {
			let (start, end) = (s.from.max(from), s.to.min(to));
			let within = if s.paragraph {
				s.from >= from && s.from < to
			} else {
				start < end
			};
			if within {
				found.push(Styled {
					from: start - from,
					to: end - from,
					..s
				});
			}
		}
		found
	}

	/// Sets how the whole document looks, or leaves it to the author's default.
	// spec: FMT#document-style
	pub fn set_style(&mut self, setting: &str, value: Option<&str>) -> Result<Vec<Op>, Refusal> {
		self.run(vec![Op::Style {
			setting: setting.to_owned(),
			value: value.map(str::to_owned),
		}])
	}

	pub fn style(&self) -> &BTreeMap<String, String> {
		&self.style
	}

	/// Whether an earlier version of the saved form would lose something.
	pub(crate) fn is_styled(&self) -> bool {
		let styled =
			|l: &Layer| !l.formats.is_empty() || l.history.iter().any(|e| !e.formatted.is_empty());
		!self.style.is_empty() || self.layers.iter().any(styled)
	}
}

impl Styled {
	fn op(self, at: u64, amend: bool) -> Op {
		Op::Format {
			from: self.from,
			to: self.to,
			paragraph: self.paragraph,
			property: self.property,
			value: self.value,
			at,
			amend,
		}
	}
}

/// Which layer formats what, while its markings are shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
pub struct StyledBy {
	pub layer: LayerId,
	pub styled: Styled,
}

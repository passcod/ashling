//! Browser bindings for the Ashling core: conversion at the boundary and nothing more.
//!
//! Offsets cross the boundary in UTF-16 code units, as the browser counts them; the core counts
//! characters.

use ashling_core::{Aside, Classified, Document, Kind, LayerId, Op, Refusal, Side, Span, View};
use serde::{Serialize, de::DeserializeOwned};
use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

/// Operations to append to the document's log.
type Ops = Vec<Ts<Op>>;
/// What in a transcript isn't meant for the text.
type Asides = Vec<Ts<Aside>>;

/// Text as plain text, for outside the editor.
#[wasm_bindgen(js_name = toPlain)]
pub fn to_plain(text: &str) -> String {
	ashling_core::to_plain(text)
}

/// The text that plain text from outside the editor stands for.
#[wasm_bindgen(js_name = fromPlain)]
pub fn from_plain(plain: &str) -> String {
	ashling_core::from_plain(plain)
}

#[wasm_bindgen]
pub struct Editor {
	doc: Document,
	/// UTF-16 offset of each character of the last projection, and its length at the end.
	units: Vec<usize>,
}

fn refused(refusal: Refusal) -> JsValue {
	serde_wasm_bindgen::to_value(&refusal).unwrap_or_else(|_| JsValue::from_str("refused"))
}

fn to_js<T: Tsify + Serialize>(value: &T) -> Result<Ts<T>, JsValue> {
	Ts::from_rust(value).map_err(|e| JsValue::from_str(&e.to_string()))
}

fn from_js<T: Tsify<JsType: Clone> + DeserializeOwned>(value: &Ts<T>) -> Result<T, JsValue> {
	value
		.to_rust()
		.map_err(|e| JsValue::from_str(&e.to_string()))
}

fn opt<T: Tsify<JsType: Clone> + DeserializeOwned>(
	value: Option<Ts<T>>,
) -> Result<Option<T>, JsValue> {
	value.as_ref().map(from_js).transpose()
}

fn ids(layers: &[Ts<LayerId>]) -> Result<Vec<LayerId>, JsValue> {
	layers.iter().map(from_js).collect()
}

fn ops(result: Result<Vec<Op>, Refusal>) -> Result<Ops, JsValue> {
	result.map_err(refused)?.iter().map(to_js).collect()
}

#[wasm_bindgen]
impl Editor {
	#[wasm_bindgen(constructor)]
	pub fn new() -> Self {
		Self::from(Document::new())
	}

	/// Rebuilds a document from its operation log.
	pub fn load(log: Ops) -> Result<Editor, JsValue> {
		let log = log.iter().map(from_js).collect::<Result<Vec<Op>, _>>()?;
		Document::replay(&log).map(Self::from).map_err(refused)
	}

	/// The document's whole state, checked to restore the same document.
	pub fn save(&self) -> Result<String, JsError> {
		self.doc.save().map_err(JsError::from)
	}

	/// Rebuilds a document from its saved state and the operations logged since.
	pub fn restore(saved: &str, log: Ops) -> Result<Editor, JsError> {
		let mut doc = Document::restore(saved)?;
		for op in &log {
			doc.apply(&op.to_rust()?)?;
		}
		Ok(Self::from(doc))
	}

	/// Applies operations made somewhere else to the same document.
	// spec: SYN#writing
	pub fn follow(&mut self, log: Ops) -> Result<(), JsError> {
		for op in &log {
			self.doc.apply(&op.to_rust()?)?;
		}
		Ok(())
	}

	/// The projection, with offsets in UTF-16 code units.
	pub fn view(&mut self) -> Result<Ts<View>, JsValue> {
		to_js(&self.projection())
	}

	pub fn export(&self) -> Result<String, JsValue> {
		self.doc.export().map_err(refused)
	}

	#[wasm_bindgen(js_name = exportWithout)]
	pub fn export_without(&self, layers: Vec<Ts<LayerId>>) -> Result<String, JsValue> {
		self.doc.export_without(&ids(&layers)?).map_err(refused)
	}

	/// What to hide of the last view to hide what these classification layers cover.
	pub fn covered(&self, layers: Vec<Ts<LayerId>>) -> Result<Vec<Ts<Span>>, JsValue> {
		let units = |Span { from, to }| Span {
			from: self.units[from],
			to: self.units[to],
		};
		let covered = self.doc.covered(&ids(&layers)?);
		covered.into_iter().map(|s| to_js(&units(s))).collect()
	}
}

/// Offsets in UTF-16 code units as offsets in characters.
fn chars_in(text: &str, unit: usize) -> usize {
	let mut units = 0;
	let before = text.chars().take_while(|c| {
		let within = units < unit;
		units += c.len_utf16();
		within
	});
	before.count()
}

impl Editor {
	fn projection(&mut self) -> View {
		let mut view = self.doc.view();
		self.units = Vec::with_capacity(view.text.len() + 1);
		let mut unit = 0;
		for c in view.text.chars() {
			self.units.push(unit);
			unit += c.len_utf16();
		}
		self.units.push(unit);
		let units = &self.units;
		for h in &mut view.hidden {
			h.at = units[h.at];
		}
		for m in &mut view.marks {
			m.from = units[m.from];
			m.to = units[m.to];
		}
		for b in &mut view.boundaries {
			b.at = units[b.at];
		}
		view
	}

	fn chars(&self, unit: usize) -> usize {
		self.units.partition_point(|&u| u < unit)
	}
}

#[wasm_bindgen]
impl Editor {
	pub fn change(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		now: f64,
		side: Option<Ts<Side>>,
	) -> Result<Ops, JsValue> {
		let side = opt(side)?;
		let (from, to) = (self.chars(from), self.chars(to));
		ops(self.doc.type_change(from, to, text, now as u64, side))
	}

	/// What floating layers cover of a range of the last view, with offsets in that range.
	pub fn classified(&self, from: usize, to: usize) -> Result<Vec<Ts<Classified>>, JsValue> {
		let start = self.chars(from);
		let classified = self.doc.classified(start, self.chars(to));
		let units = |at: usize| self.units[start + at] - self.units[start];
		classified
			.into_iter()
			.map(|c| {
				to_js(&Classified {
					from: units(c.from),
					to: units(c.to),
					..c
				})
			})
			.collect()
	}

	/// Changes the text as `change` does, and classifies parts of what it puts in.
	pub fn paste(
		&mut self,
		from: usize,
		to: usize,
		text: &str,
		classified: Vec<Ts<Classified>>,
		now: f64,
		side: Option<Ts<Side>>,
	) -> Result<Ops, JsValue> {
		let side = opt(side)?;
		let (from, to) = (self.chars(from), self.chars(to));
		let classified = classified
			.iter()
			.map(|c| {
				let c = from_js(c)?;
				Ok(Classified {
					from: chars_in(text, c.from),
					to: chars_in(text, c.to),
					..c
				})
			})
			.collect::<Result<Vec<_>, JsValue>>()?;
		ops(self.doc.paste(from, to, text, classified, now as u64, side))
	}

	pub fn dictate(
		&mut self,
		at: usize,
		transcript: &str,
		more: Option<Ts<LayerId>>,
		now: f64,
	) -> Result<Ops, JsValue> {
		let at = self.chars(at);
		let more = opt(more)?;
		ops(self.doc.dictate(at, transcript, more, now as u64))
	}

	/// The layer of the transcript put in last.
	#[wasm_bindgen(js_name = transcriptLayer)]
	pub fn transcript_layer(&self) -> Result<Option<Ts<LayerId>>, JsValue> {
		self.doc.transcript_layer().as_ref().map(to_js).transpose()
	}

	#[wasm_bindgen(js_name = markAsides)]
	pub fn mark_asides(
		&mut self,
		transcript: &str,
		marks: Asides,
		now: f64,
	) -> Result<Ops, JsValue> {
		let marks = marks
			.iter()
			.map(from_js)
			.collect::<Result<Vec<Aside>, _>>()?;
		ops(self.doc.mark_asides(transcript, &marks, now as u64))
	}

	pub fn declare(
		&mut self,
		from: usize,
		to: usize,
		layer: Option<Ts<LayerId>>,
		now: f64,
	) -> Result<Ops, JsValue> {
		let layer = opt(layer)?;
		let (from, to) = (self.chars(from), self.chars(to));
		ops(self.doc.declare_area(from, to, layer, None, now as u64))
	}

	#[wasm_bindgen(js_name = newLayer)]
	pub fn new_layer(
		&mut self,
		kind: Ts<Kind>,
		floating: bool,
		name: Option<String>,
		now: f64,
	) -> Result<Ops, JsValue> {
		let kind = from_js(&kind)?;
		ops(self.doc.start_layer(kind, floating, name, now as u64))
	}

	#[wasm_bindgen(js_name = setState)]
	pub fn set_state(
		&mut self,
		layer: Ts<LayerId>,
		applied: bool,
		shown: bool,
	) -> Result<Ops, JsValue> {
		let layer = from_js(&layer)?;
		ops(self.doc.change_state(layer, applied, shown))
	}

	pub fn revert(&mut self, layer: Ts<LayerId>, area: usize, now: f64) -> Result<Ops, JsValue> {
		let layer = from_js(&layer)?;
		ops(self.doc.revert_area(layer, area, now as u64))
	}

	pub fn fork(&mut self) -> Result<Ops, JsValue> {
		ops(self.doc.fork_preview())
	}

	#[wasm_bindgen(js_name = leavePreview)]
	pub fn leave_preview(&mut self) -> Result<Ops, JsValue> {
		ops(self.doc.exit_preview())
	}

	pub fn undo(&mut self) -> Result<Ops, JsValue> {
		ops(self.doc.undo_edit())
	}

	pub fn redo(&mut self) -> Result<Ops, JsValue> {
		ops(self.doc.redo_edit())
	}
}

impl Default for Editor {
	fn default() -> Self {
		Self::new()
	}
}

impl From<Document> for Editor {
	fn from(doc: Document) -> Self {
		let mut editor = Self {
			doc,
			units: Vec::new(),
		};
		editor.projection();
		editor
	}
}

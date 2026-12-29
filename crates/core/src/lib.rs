//! The layer model of Ashling's editor: a document built from layers of areas, their states,
//! projection, editing, reverts, forks and the operation log that keeps it.

pub use crate::{
	atoms::AtomId,
	classified::Classified,
	dictation::{Aside, AsideKind, sentences},
	document::{Branch, BranchId, Document, ForkOrigin, Refusal, State},
	edit::Side,
	layer::{Kind, LayerId, RevertRecord},
	op::{IDLE, Op},
	saved::Unreadable,
	view::{AreaView, Boundary, Hidden, LayerView, Mark, Span, View},
};

mod atoms;
mod classified;
mod dictation;
mod document;
mod edit;
mod fork;
mod layer;
mod op;
mod saved;
mod view;

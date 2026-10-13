//! Previewers mounted by the registry. One module per kind.

pub(crate) mod binary;
pub(crate) mod markdown;
pub(crate) mod pdf;
pub(crate) mod raster;
pub(crate) mod svg;
pub(crate) mod text;

pub(crate) use binary::binary_message;
pub(crate) use binary::BinaryPreviewer;
pub(crate) use markdown::MarkdownPreviewer;
pub(crate) use pdf::PdfPreviewer;
pub(crate) use raster::RasterPreviewer;
pub(crate) use svg::SvgPreviewer;
pub(crate) use text::TextPreviewer;

//! Previewers mounted by the registry. One module per kind.

pub(crate) mod pdf;
pub(crate) mod raster;
pub(crate) mod svg;

pub(crate) use pdf::PdfPreviewer;
pub(crate) use raster::RasterPreviewer;
pub(crate) use svg::SvgPreviewer;

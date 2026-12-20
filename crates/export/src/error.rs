pub const MAX_PNG_SIDE: u32 = 12_000;

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("the image would be {width} x {height} px, above the {MAX_PNG_SIDE} px limit")]
    ImageTooLarge { width: u64, height: u64 },
    #[error("the scale must be a positive number of pixels per millimetre")]
    InvalidScale,
    #[error("PNG encoding failed: {0}")]
    Encode(String),
    #[error("PDF writing failed: {0}")]
    Pdf(String),
}

pub mod local;
pub mod source;
pub mod ytdlp;

pub use local::LocalResolver;
pub use source::{
    AuthorizedUrlRules, MediaSource, ResolveError, ResolveFailureKind, ResolvedSource,
    SourceResolver,
};
pub use ytdlp::YtDlpResolver;

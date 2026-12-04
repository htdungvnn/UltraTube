use ultratube_core::Error;

/// Errors of the optional sign-in flow. Distinct from [`ultratube_core::Error`]
/// so the UI can map each authentication state to its clear English message
/// (login spec PART 4.5).
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(
        "Google sign-in is not configured. Add an OAuth client ID in Settings (see docs/login.md)."
    )]
    NotConfigured,
    #[error("Sign-in was cancelled or permission was denied.")]
    Denied,
    #[error("Sign-in could not be validated. Please try again.")]
    StateMismatch,
    #[error("Sign-in window was closed before finishing.")]
    Cancelled,
    #[error("Sign-in timed out. Please try again.")]
    Timeout,
    #[error("Network error during sign-in: {0}")]
    Network(String),
    #[error("Google rejected the sign-in ({status}): {message}")]
    OAuth { status: u16, message: String },
    #[error("Credentials could not be stored securely: {0}")]
    Storage(String),
    #[error("Your session has expired. Please sign in again.")]
    SessionExpired,
    #[error("{0}")]
    Internal(String),
}

impl AuthError {
    /// Mapping into the shared error type used by the app runtime.
    pub fn into_core(self) -> Error {
        match self {
            AuthError::Network(msg) => Error::Http(msg),
            AuthError::OAuth { status, message } => Error::YouTubeApi { status, message },
            AuthError::SessionExpired => Error::SessionExpired,
            other => Error::Auth(other.to_string()),
        }
    }
}

pub type AuthResult<T> = std::result::Result<T, AuthError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_user_friendly_english() {
        let e = AuthError::Denied;
        assert!(e.to_string().contains("denied"));
        let e = AuthError::StateMismatch;
        assert!(e.to_string().contains("try again"));
    }

    #[test]
    fn maps_into_core_error_kinds() {
        assert!(matches!(
            AuthError::Network("offline".into()).into_core(),
            Error::Http(_)
        ));
        assert!(matches!(
            AuthError::OAuth {
                status: 400,
                message: "invalid_grant".into()
            }
            .into_core(),
            Error::YouTubeApi { status: 400, .. }
        ));
        assert!(matches!(
            AuthError::Storage("locked".into()).into_core(),
            Error::Auth(_)
        ));
    }
}

//! A native app's OIDC client, without the browser: the reference for what
//! the shells do (AppAuth on Android, `ASWebAuthenticationSession` on iOS)
//! against Authentik, here against dev-oidc (`docs/dev-oidc.md`).
//!
//! - [`NativeClient::login`]: discovery, then an Authorization Code + PKCE
//!   (`S256`) request with `state` and `nonce`. The browser's part is a GET
//!   that dev-oidc answers with a 302 to the app's redirect URI, since a
//!   `login_hint` (or its signed-in user) needs no page. Then `state` is
//!   checked, the code is exchanged with the verifier, and the ID token's
//!   `nonce` is checked.
//! - [`NativeClient::refresh`]: `grant_type=refresh_token`. Authentik may or
//!   may not rotate the refresh token (its threshold setting); when the
//!   response has none, the old one stays valid and is kept, as AppAuth's
//!   `AuthState` does.

use std::collections::HashMap;

use habits_dev_oidc::{pkce_challenge, pkce_verifier, unverified_claims};
use reqwest::StatusCode;
use serde_json::Value;

/// What the app keeps (Keystore / Keychain).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenSet {
    pub access_token: String,
    pub id_token: String,
    /// Present when `offline_access` was granted.
    pub refresh_token: Option<String>,
    pub expires_in: i64,
    pub scope: String,
}

#[derive(Debug, thiserror::Error)]
pub enum OidcError {
    #[error("transport: {0}")]
    Transport(String),
    /// The authorization endpoint answered without redirecting to the app,
    /// or redirected with an error.
    #[error("authorization failed: {0}")]
    Authorize(String),
    /// The token endpoint's RFC 6749 §5.2 error.
    #[error("token endpoint: HTTP {status}: {error}: {description}")]
    Token {
        status: StatusCode,
        error: String,
        description: String,
    },
    #[error("invalid response: {0}")]
    Invalid(String),
}

fn transport(e: reqwest::Error) -> OidcError {
    OidcError::Transport(e.to_string())
}

/// A public client: endpoints from discovery, its id and redirect URI.
#[derive(Clone, Debug)]
pub struct NativeClient {
    http: reqwest::Client,
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub client_id: String,
    pub redirect_uri: String,
    /// Requested scopes; `offline_access` is what yields a refresh token.
    pub scope: String,
}

impl NativeClient {
    /// Reads `<issuer>.well-known/openid-configuration`.
    pub async fn discover(
        issuer: &str,
        client_id: &str,
        redirect_uri: &str,
    ) -> Result<NativeClient, OidcError> {
        // The browser follows nothing here: the 302 to the app is the answer.
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(transport)?;
        let url = format!(
            "{}/.well-known/openid-configuration",
            issuer.trim_end_matches('/')
        );
        let doc: Value = http
            .get(&url)
            .send()
            .await
            .map_err(transport)?
            .error_for_status()
            .map_err(transport)?
            .json()
            .await
            .map_err(transport)?;
        let field = |k: &str| {
            doc[k]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| OidcError::Invalid(format!("discovery has no {k}")))
        };
        if field("issuer")? != issuer {
            return Err(OidcError::Invalid(format!(
                "discovery issuer {} is not {issuer}",
                doc["issuer"]
            )));
        }
        Ok(NativeClient {
            http,
            issuer: issuer.to_owned(),
            authorization_endpoint: field("authorization_endpoint")?,
            token_endpoint: field("token_endpoint")?,
            client_id: client_id.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
            scope: "openid email profile offline_access".to_owned(),
        })
    }

    /// Signs `login_hint` in and returns its tokens.
    pub async fn login(&self, login_hint: &str) -> Result<TokenSet, OidcError> {
        let verifier = pkce_verifier();
        let state = pkce_verifier();
        let nonce = pkce_verifier();
        let resp = self
            .http
            .get(&self.authorization_endpoint)
            .query(&[
                ("client_id", self.client_id.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("response_type", "code"),
                ("scope", self.scope.as_str()),
                ("state", state.as_str()),
                ("nonce", nonce.as_str()),
                ("code_challenge", pkce_challenge(&verifier).as_str()),
                ("code_challenge_method", "S256"),
                ("login_hint", login_hint),
            ])
            .send()
            .await
            .map_err(transport)?;
        let location = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                OidcError::Authorize(format!("HTTP {} without a redirect", resp.status()))
            })?;
        // What the app's redirect handler receives.
        let callback = location
            .strip_prefix(self.redirect_uri.as_str())
            .and_then(|rest| rest.strip_prefix('?'))
            .ok_or_else(|| OidcError::Authorize(format!("redirected elsewhere: {location}")))?;
        let params: HashMap<String, String> = reqwest::Url::parse(&format!("x:/?{callback}"))
            .map_err(|e| OidcError::Authorize(e.to_string()))?
            .query_pairs()
            .into_owned()
            .collect();
        if params.get("state") != Some(&state) {
            return Err(OidcError::Authorize("state mismatch".into()));
        }
        if let Some(error) = params.get("error") {
            return Err(OidcError::Authorize(format!(
                "{error}: {}",
                params.get("error_description").cloned().unwrap_or_default()
            )));
        }
        let code = params
            .get("code")
            .ok_or_else(|| OidcError::Authorize("no code".into()))?;
        let tokens = self
            .token(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.redirect_uri),
                ("code_verifier", &verifier),
                ("client_id", &self.client_id),
            ])
            .await?;
        let id = unverified_claims(&tokens.id_token)
            .ok_or_else(|| OidcError::Invalid("id_token is not a JWT".into()))?;
        if id["nonce"].as_str() != Some(nonce.as_str()) {
            return Err(OidcError::Invalid("id_token nonce mismatch".into()));
        }
        Ok(tokens)
    }

    /// New tokens from `tokens.refresh_token`; keeps it when the response
    /// does not rotate it.
    pub async fn refresh(&self, tokens: &TokenSet) -> Result<TokenSet, OidcError> {
        let refresh_token = tokens
            .refresh_token
            .as_deref()
            .ok_or_else(|| OidcError::Invalid("no refresh token (offline_access?)".into()))?;
        let mut fresh = self
            .token(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", &self.client_id),
            ])
            .await?;
        if fresh.refresh_token.is_none() {
            fresh.refresh_token = tokens.refresh_token.clone();
        }
        Ok(fresh)
    }

    async fn token(&self, form: &[(&str, &str)]) -> Result<TokenSet, OidcError> {
        let resp = self
            .http
            .post(&self.token_endpoint)
            .form(form)
            .send()
            .await
            .map_err(transport)?;
        let status = resp.status();
        let body: Value = resp.json().await.map_err(transport)?;
        if !status.is_success() {
            return Err(OidcError::Token {
                status,
                error: body["error"].as_str().unwrap_or_default().to_owned(),
                description: body["error_description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
        let text = |k: &str| {
            body[k]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| OidcError::Invalid(format!("token response has no {k}")))
        };
        if text("token_type")? != "Bearer" {
            return Err(OidcError::Invalid(format!(
                "token_type {}",
                body["token_type"]
            )));
        }
        Ok(TokenSet {
            access_token: text("access_token")?,
            id_token: text("id_token")?,
            refresh_token: body["refresh_token"].as_str().map(str::to_owned),
            expires_in: body["expires_in"]
                .as_i64()
                .ok_or_else(|| OidcError::Invalid("no expires_in".into()))?,
            scope: body["scope"].as_str().unwrap_or_default().to_owned(),
        })
    }
}

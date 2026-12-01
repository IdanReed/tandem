//! `dev-oidc`: a local stand-in for Authentik (see the library docs).
//!
//! ```text
//! dev-oidc serve --key /tmp/dev-oidc.json            # issuer on 127.0.0.1:10311
//! dev-oidc mint  --key /tmp/dev-oidc.json --sub alice
//! dev-oidc keygen --out /tmp/dev-oidc.json --alg ES256
//! ```

use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use habits_dev_oidc::{Alg, DEFAULT_AUDIENCE, DEFAULT_SLUG, Issuer, SigningKey, TokenSpec};

const DEFAULT_LISTEN: &str = "127.0.0.1:10311";

#[derive(Parser)]
#[command(
    name = "dev-oidc",
    version,
    about = "Test OIDC issuer mirroring Authentik"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve discovery and JWKS at http://<listen>/application/o/<slug>/.
    Serve {
        #[arg(long, default_value = DEFAULT_LISTEN)]
        listen: SocketAddr,
        /// Key file; generated (with --alg) if missing.
        #[arg(long)]
        key: PathBuf,
        #[arg(long, value_enum, default_value_t = Alg::RS256)]
        alg: Alg,
        #[arg(long, default_value = DEFAULT_SLUG)]
        slug: String,
        /// Issuer URL to advertise, if not http://<listen>/application/o/<slug>/.
        #[arg(long)]
        issuer: Option<String>,
    },
    /// Print a signed access token.
    Mint {
        #[arg(long)]
        key: PathBuf,
        #[arg(long)]
        sub: String,
        /// preferred_username (defaults to the sub).
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        email: Option<String>,
        /// Client id: `aud` and `azp`.
        #[arg(long, default_value = DEFAULT_AUDIENCE)]
        audience: String,
        /// `iss`; defaults to the issuer of `serve` with default flags.
        #[arg(long)]
        issuer: Option<String>,
        /// Lifetime in seconds.
        #[arg(long, default_value_t = 3600)]
        ttl: i64,
    },
    /// Write a new key file.
    Keygen {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum, default_value_t = Alg::RS256)]
        alg: Alg,
    },
}

fn default_issuer() -> String {
    habits_dev_oidc::issuer_url(DEFAULT_LISTEN.parse().expect("valid"), DEFAULT_SLUG)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Command::Serve {
            listen,
            key,
            alg,
            slug,
            issuer,
        } => {
            let key = SigningKey::load_or_generate(&key, alg)?;
            let listener = tokio::net::TcpListener::bind(listen).await?;
            let addr = listener.local_addr()?;
            let url = issuer.unwrap_or_else(|| habits_dev_oidc::issuer_url(addr, &slug));
            let issuer = Issuer::new(url, DEFAULT_AUDIENCE, key);
            println!("dev-oidc: issuer {}", issuer.url());
            println!("dev-oidc: jwks   {}", issuer.jwks_url());
            let _running = habits_dev_oidc::serve(listener, issuer)?;
            tokio::signal::ctrl_c().await?;
        }
        Command::Mint {
            key,
            sub,
            username,
            email,
            audience,
            issuer,
            ttl,
        } => {
            let key = SigningKey::load(&key)?;
            let issuer = Issuer::new(issuer.unwrap_or_else(default_issuer), audience, key);
            let mut spec = TokenSpec::new(sub).ttl_secs(ttl);
            spec.username = username;
            spec.email = email;
            println!("{}", issuer.mint(&spec));
        }
        Command::Keygen { out, alg } => {
            let key = SigningKey::generate(alg)?;
            key.save(&out)?;
            println!(
                "dev-oidc: wrote {} key {} to {}",
                match alg {
                    Alg::RS256 => "RS256",
                    Alg::ES256 => "ES256",
                },
                key.kid(),
                out.display()
            );
        }
    }
    Ok(())
}

//! MCP (Model Context Protocol) server exposing name generation as a tool.
//!
//! Available over Streamable HTTP at `/mcp` (behind the same API key as the
//! REST API) and over stdio (`name-generator --stdio`).

use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{Json, ServerHandler, tool, tool_handler, tool_router};

use crate::{
    Data, NamesRequest, NamesResponse, SurnamesRequest, SurnamesResponse, generate,
    generate_surnames,
};

#[derive(Clone)]
pub struct NameServer {
    data: Arc<Data>,
    #[allow(dead_code, reason = "read by the code tool_handler generates")]
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl NameServer {
    pub fn new(data: Arc<Data>) -> Self {
        Self {
            data,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Generate realistic first names for people born in England and Wales, \
            given each person's gender and year of birth. Names are drawn at random from \
            the ONS top 100 baby names for the nearest year on record (1904-2024, every \
            10 years), uniformly by default or weighted by popularity if `weighted` is \
            true. All returned names are distinct, and none are in `forbidden`."
    )]
    fn generate_names(
        &self,
        Parameters(req): Parameters<NamesRequest>,
    ) -> Result<Json<NamesResponse>, String> {
        generate(&self.data.first_names, &req)
            .map(Json)
            .map_err(|e| e.message().to_owned())
    }

    #[tool(
        description = "Generate realistic British surnames (last names). Surnames are drawn \
            at random from the 5,000 most common surnames of babies registered in England \
            and Wales from 1996 to 2025 (ONS), uniformly by default or weighted by how \
            common they are if `weighted` is true. Surnames don't depend on gender or birth \
            year. All returned surnames are distinct, and none are in `forbidden`. Pair with \
            generate_names for full names."
    )]
    fn generate_surnames(
        &self,
        Parameters(req): Parameters<SurnamesRequest>,
    ) -> Result<Json<SurnamesResponse>, String> {
        generate_surnames(&self.data.surnames, &req)
            .map(Json)
            .map_err(|e| e.message().to_owned())
    }
}

#[tool_handler]
impl ServerHandler for NameServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "Use generate_names to get plausible first names for people from England \
                 and Wales by gender and birth year, and generate_surnames to get \
                 plausible British surnames.",
            )
    }
}

/// Streamable HTTP service for mounting into the Axum router.
///
/// Runs statelessly with plain JSON responses: the tool has no state and sends
/// no notifications, so no sessions or SSE streams are needed. Host header
/// validation (a DNS-rebinding defence for unauthenticated local servers) is
/// disabled because the endpoint requires the API key and must work behind
/// whatever hostname it is deployed on.
pub fn http_service(data: Arc<Data>) -> StreamableHttpService<NameServer, LocalSessionManager> {
    StreamableHttpService::new(
        move || Ok(NameServer::new(data.clone())),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .disable_allowed_hosts(),
    )
}

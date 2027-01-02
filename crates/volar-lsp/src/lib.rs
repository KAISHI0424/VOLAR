//! VOLAR language server (T502): AVL files in editors over the Language Server
//! Protocol. The VS Code extension in `editors/vscode` starts it on stdio.
//!
//! It tracks open documents and publishes VOLAR's error checks for `.avl`
//! files (T503) and `.mass` files (T514). For `.avl` files it also gives
//! the outline (T504), the model tree for the extension (`volar/model`,
//! T505), the 3D geometry (`volar/geometry`, T512), hover help on keywords and numbers (T507), column hints before
//! each number (T508), links to airfoil and body files and folding of
//! SURFACE, BODY and SECTION blocks (T509), keyword completion (T516), go to definition and references for
//! CONTROL and DESIGN names (T517), and runs a case with the `volar` program
//! (`volar/run`, T118); for `.mass` files, hover help
//! and column hints (T515); for sweep files (`volar-sweep`), the parser's
//! error, the parsed form (`volar/sweep`, T1614) and form changes as text
//! edits (`volar/sweepEdit`, T1615).

/// The error for bad `volar/run` parameters.
const RUN_PARAMS: &str = "bad volar/run parameters (case is a number from 1; derivatives, modes and elements are true or false; fresh is true or false, true only with modes true; forces, downwash and pressures are true or false, none true without elements; trimCl is a finite number and trimVelocity a positive one, not both; trimLoadFactor is a finite number, not with trimCl or modes; trimCg and trimStaticMargin are finite numbers, not both; zeroMoments holds lists of control names under cm, roll and yaw; levels is CAT,CLASS such as A,IIL; conditions and criticalMach are true or false; eig is a file name, only with modes true; technologyFactor is a positive number, only with criticalMach true; sectionPolars is true or false; decamber is true or false, true only with sectionPolars true; forceOptions holds trailing-legs, no-profile-drag or body-velocity, each once; casesOf is the URI of a file; shear, convergence and wholeAngles are true or false)";

pub mod airfoil;
pub mod bare_sections;
pub mod completion;
pub mod cores;
pub mod diagnostics;
pub mod document;
pub mod fix_all;
pub mod geometry;
pub mod hints;
pub mod hover;
pub mod layout;
pub mod links;
pub mod lone_halves;
pub mod mass;
pub mod mass_table;
pub mod model;
pub mod new_mass;
pub mod outline;
pub mod program;
pub mod reference_size;
pub mod renames;
pub mod run;
pub mod same_place;
pub mod sensitivities;
pub mod side_file;
pub mod split_wings;
pub mod stl;
pub mod sweep;
pub mod sweep_edit;
pub mod variables;

use std::collections::HashMap;
use std::path::PathBuf;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    Cancel, DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Notification as _,
};
use lsp_types::{
    InitializeResult, PositionEncodingKind, ServerCapabilities, ServerInfo,
    TextDocumentSyncCapability, TextDocumentSyncKind, TextDocumentSyncOptions, Uri,
};

pub use document::Document;

/// What the server can do; sent in its `initialize` answer.
pub fn capabilities() -> ServerCapabilities {
    ServerCapabilities {
        position_encoding: Some(PositionEncodingKind::UTF16),
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::INCREMENTAL),
                ..TextDocumentSyncOptions::default()
            },
        )),
        document_symbol_provider: Some(lsp_types::OneOf::Left(true)),
        hover_provider: Some(lsp_types::HoverProviderCapability::Simple(true)),
        inlay_hint_provider: Some(lsp_types::OneOf::Left(true)),
        completion_provider: Some(lsp_types::CompletionOptions::default()),
        definition_provider: Some(lsp_types::OneOf::Left(true)),
        references_provider: Some(lsp_types::OneOf::Left(true)),
        document_link_provider: Some(lsp_types::DocumentLinkOptions {
            resolve_provider: Some(false),
            work_done_progress_options: Default::default(),
        }),
        folding_range_provider: Some(lsp_types::FoldingRangeProviderCapability::Simple(true)),
        // T1946: quick fixes for unknown sweep columns.
        // T3083: VS Code offers its "Fix All" only to a server that names the kind.
        code_action_provider: Some(lsp_types::CodeActionProviderCapability::Options(
            lsp_types::CodeActionOptions {
                code_action_kinds: Some(vec![
                    lsp_types::CodeActionKind::QUICKFIX,
                    lsp_types::CodeActionKind::REFACTOR,
                    lsp_types::CodeActionKind::SOURCE,
                    lsp_types::CodeActionKind::SOURCE_FIX_ALL,
                ]),
                ..lsp_types::CodeActionOptions::default()
            },
        )),
        // T2471: renaming a control in the .avl and .run files together.
        // T2481: a .run control name's lines highlighted.
        document_highlight_provider: Some(lsp_types::OneOf::Left(true)),
        // T2473: with a prepare step that names the control's range.
        rename_provider: Some(lsp_types::OneOf::Right(lsp_types::RenameOptions {
            prepare_provider: Some(true),
            work_done_progress_options: Default::default(),
        })),
        ..ServerCapabilities::default()
    }
}

/// The server's full `initialize` answer.
pub fn initialize_result() -> InitializeResult {
    InitializeResult {
        capabilities: capabilities(),
        server_info: Some(ServerInfo {
            name: "volar-lsp".to_string(),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
        }),
    }
}

/// The language id of AVL configuration files (`editors/vscode/package.json`).
pub const AVL_LANGUAGE: &str = "avl";

/// The language id of AVL mass files.
pub const MASS_LANGUAGE: &str = "avl-mass";

/// T3066: the language id of section polars' side files (`NAME.polars`).
pub const SIDE_LANGUAGE: &str = "avl-polars";

/// The language id of VOLAR sweep files (`volar sweep`'s TOML).
pub const SWEEP_LANGUAGE: &str = "volar-sweep";

/// The language id of AVL run-case files (T1619: open ones are read in
/// place of the file on disk for `volar/runCases`).
pub const RUN_LANGUAGE: &str = "avl-run";

/// T3218: the request that marks files which are not open.
pub const CHECK_METHOD: &str = "volar/checkFiles";

/// The server's state: the open documents and the messages waiting to go
/// to the client.
#[derive(Debug, Clone, Default)]
pub struct Server {
    documents: HashMap<Uri, (Document, String)>,
    /// Notifications for the client (diagnostics, log messages); drained by
    /// the main loop.
    outbox: Vec<Notification>,
    /// The `volar` program for `volar/run`, when set by [`Server::set_cli`]
    /// (otherwise [`run::cli_path`] finds it).
    cli: Option<Option<PathBuf>>,
    /// T2382: requests for the client (`workspace/inlayHint/refresh`);
    /// drained by the main loop.
    requests: Vec<Request>,
    /// T2382: whether the client takes `workspace/inlayHint/refresh`.
    inlay_refresh: bool,
    /// T2382: the id of the next request to the client.
    next_request: i32,
    /// T2507: the client's `volar.startValueHints` setting (off until it says so).
    start_value_hints: bool,
    /// T3218: the files of the last `volar/checkFiles`, whose marks stay
    /// and follow the disk while no editor has them open.
    checked: Vec<Uri>,
}

/// T3233: the language of a file that no editor has open, by its name, as
/// the extension's package.json has it; any other name is a model's.
fn language_of(path: &std::path::Path) -> &'static str {
    let name = path.to_string_lossy().to_ascii_lowercase();
    [
        (".mass", MASS_LANGUAGE),
        (".run", RUN_LANGUAGE),
        (".polars", SIDE_LANGUAGE),
        (".sweep.toml", SWEEP_LANGUAGE),
    ]
    .into_iter()
    .find_map(|(end, language)| name.ends_with(end).then_some(language))
    .unwrap_or(AVL_LANGUAGE)
}

impl Server {
    /// A server with no open documents.
    pub fn new() -> Self {
        Self::default()
    }

    /// An open document.
    pub fn document(&self, uri: &Uri) -> Option<&Document> {
        self.documents.get(uri).map(|(d, _)| d)
    }

    /// Use `cli` as the `volar` program for `volar/run` (`None`: no program,
    /// as when none is found), instead of looking it up.
    pub fn set_cli(&mut self, cli: Option<PathBuf>) {
        self.cli = Some(cli);
    }

    /// The editor text of the open document of language `language` at
    /// `path` (T1619), if there is one.
    fn open_text(&self, path: &std::path::Path, language: &str) -> Option<&str> {
        self.documents.iter().find_map(|(uri, (doc, lang))| {
            (lang == language && diagnostics::uri_to_path(uri).is_some_and(|p| same_path(&p, path)))
                .then(|| doc.text())
        })
    }

    /// The text of the file at `path`: its editor's when it is open, by the
    /// path and not by the client's spelling of the URI (VS Code on Windows
    /// writes `file:///c%3A/...`, [`diagnostics::path_to_uri`] `c:`), else
    /// the file's on disk.
    fn text_at(&self, path: &std::path::Path) -> Option<String> {
        let open = self
            .documents
            .iter()
            .find(|(uri, _)| diagnostics::uri_to_path(uri).is_some_and(|p| same_path(&p, path)));
        match open {
            Some((_, (doc, _))) => Some(doc.text().to_string()),
            None => std::fs::read(path).ok().map(|b| diagnostics::file_text(&b)),
        }
    }

    /// T2382: note what the client said it supports in `initialize`
    /// (`workspace.inlayHint.refreshSupport`).
    pub fn set_client_capabilities(&mut self, caps: &lsp_types::ClientCapabilities) {
        self.inlay_refresh = caps
            .workspace
            .as_ref()
            .and_then(|w| w.inlay_hint.as_ref())
            .and_then(|h| h.refresh_support)
            .unwrap_or(false);
    }

    /// T2382: queue `workspace/inlayHint/refresh` when the client takes it.
    pub fn refresh_inlay_hints(&mut self) {
        if !self.inlay_refresh {
            return;
        }
        self.next_request += 1;
        self.requests.push(Request::new(
            RequestId::from(format!("volar-{}", self.next_request)),
            <lsp_types::request::InlayHintRefreshRequest as lsp_types::request::Request>::METHOD
                .to_string(),
            serde_json::Value::Null,
        ));
    }

    /// T2382: take the requests waiting for the client, oldest first.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// How many documents are open.
    pub fn open_documents(&self) -> usize {
        self.documents.len()
    }

    /// Take the notifications waiting for the client, oldest first.
    pub fn take_outbox(&mut self) -> Vec<Notification> {
        std::mem::take(&mut self.outbox)
    }

    fn log(&mut self, message: String) {
        self.outbox.push(Notification::new(
            lsp_types::notification::LogMessage::METHOD.to_string(),
            lsp_types::LogMessageParams {
                typ: lsp_types::MessageType::WARNING,
                message,
            },
        ));
    }

    /// Queue the diagnostics of an open document (none for languages that
    /// have no checks).
    fn publish(&mut self, uri: &Uri) {
        if let Some((found, version)) = self.open_diagnostics(uri) {
            self.send_diagnostics(uri.clone(), found, Some(version));
        }
    }

    /// The diagnostics of an open document and its version (`None`: not
    /// open, or a language that has no checks).
    fn open_diagnostics(&self, uri: &Uri) -> Option<(Vec<lsp_types::Diagnostic>, i32)> {
        let (doc, language) = self.documents.get(uri)?;
        let found = self.diagnostics_of(language, doc.text(), uri)?;
        Some((found, doc.version()))
    }

    /// The diagnostics of the file `uri` of `language` with this text
    /// (`None`: a language that has no checks).
    fn diagnostics_of(
        &self,
        language: &str,
        text: &str,
        uri: &Uri,
    ) -> Option<Vec<lsp_types::Diagnostic>> {
        let path = diagnostics::uri_to_path(uri);
        Some(match language {
            AVL_LANGUAGE => {
                let path = diagnostics::saved_path(uri);
                diagnostics::avl_diagnostics(text, path.as_deref())
            }
            MASS_LANGUAGE => diagnostics::mass_diagnostics(text, path.as_deref()),
            SWEEP_LANGUAGE => sweep::sweep_diagnostics_at(text, path.as_deref()),
            // T2424: AVL's reading warnings, with the model's controls.
            RUN_LANGUAGE => run::run_diagnostics(text, path.as_deref()),
            SIDE_LANGUAGE => self.side_diagnostics(text, &path?),
            _ => return None,
        })
    }

    /// T3218: the marks of the file `uri` as it is on disk (`None`: it
    /// can't be read), T3233: of the kind its name says.
    fn saved_diagnostics(&self, uri: &Uri) -> Option<Vec<lsp_types::Diagnostic>> {
        let path = diagnostics::uri_to_path(uri)?;
        let text = diagnostics::file_text(&std::fs::read(&path).ok()?);
        // As an editor shows it: without a byte order mark.
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        self.diagnostics_of(language_of(&path), text, uri)
    }

    /// T3218: queue the marks of a checked file that no editor has open:
    /// those of the file on disk, none when it is gone.
    fn publish_checked(&mut self, uri: &Uri) {
        if !self.documents.contains_key(uri) {
            let found = self.saved_diagnostics(uri).unwrap_or_default();
            self.send_diagnostics(uri.clone(), found, None);
        }
    }

    /// T3218: mark the files `uris`, open or not, and follow the closed
    /// ones on disk from now on in place of those checked before. Per file:
    /// how many errors and warnings it has, null when it can't be read.
    fn check_files(&mut self, uris: Vec<Uri>) -> serde_json::Value {
        for old in std::mem::take(&mut self.checked) {
            if !uris.contains(&old) && !self.documents.contains_key(&old) {
                self.clear(old);
            }
        }
        let mut files = Vec::new();
        for uri in &uris {
            let open = self.open_diagnostics(uri).map(|(found, _)| found);
            let found = open.or_else(|| self.saved_diagnostics(uri));
            let count = |severity| {
                let marks = found.as_ref()?.iter();
                Some(marks.filter(|d| d.severity == Some(severity)).count())
            };
            files.push(serde_json::json!({
                "uri": uri.as_str(),
                "errors": count(lsp_types::DiagnosticSeverity::ERROR),
                "warnings": count(lsp_types::DiagnosticSeverity::WARNING),
            }));
            if !self.documents.contains_key(uri) {
                self.send_diagnostics(uri.clone(), found.unwrap_or_default(), None);
            }
        }
        self.checked = uris;
        serde_json::json!({ "files": files })
    }

    fn send_diagnostics(
        &mut self,
        uri: Uri,
        diagnostics: Vec<lsp_types::Diagnostic>,
        version: Option<i32>,
    ) {
        self.outbox.push(Notification::new(
            lsp_types::notification::PublishDiagnostics::METHOD.to_string(),
            lsp_types::PublishDiagnosticsParams {
                uri,
                diagnostics,
                version,
            },
        ));
    }

    /// T3066: the marks on the side file `side`, with its model as the
    /// editor has it, or else as it is on disk.
    fn side_diagnostics(&self, text: &str, side: &std::path::Path) -> Vec<lsp_types::Diagnostic> {
        let model = self.side_model(side);
        let model = model.as_ref().map(|(m, t)| (m.as_path(), t.as_str()));
        side_file::side_diagnostics(text, side, model)
    }

    /// The model of the side file `side`: its path, and its text as the
    /// editor has it or else as it is on disk.
    fn side_model(&self, side: &std::path::Path) -> Option<(std::path::PathBuf, String)> {
        side_file::model_of(side).and_then(|m| {
            let open = self.open_text(&m, AVL_LANGUAGE).map(str::to_string);
            let saved = || {
                Some(
                    volar_io::text::decode(&std::fs::read(&m).ok()?)
                        .text
                        .into_owned(),
                )
            };
            let text = open.or_else(saved)?;
            Some((m, text))
        })
    }

    /// T3216: the total's hint `h` of the mass file `text` at `path` with the
    /// apparent mass of the model beside it (as its editor has it) in its
    /// tooltip; `h` itself where there is none or AVL refuses it.
    fn with_apparent_mass(
        &self,
        h: lsp_types::InlayHint,
        text: &str,
        path: Option<&std::path::Path>,
    ) -> lsp_types::InlayHint {
        let model = path.and_then(|p| side_file::model_beside(p, "mass"));
        let words = model.and_then(|m| {
            let bytes = match self.open_text(&m, AVL_LANGUAGE) {
                Some(open) => diagnostics::load_bytes(open, Some(&m)),
                None => std::fs::read(&m).ok()?,
            };
            mass::apparent_words(text, &m, &bytes)
        });
        mass::with_words(h, words.as_deref())
    }

    /// T3067: `read` with the side file's folder and its model, when that
    /// can be read.
    fn with_side_model<T>(
        &self,
        side: &std::path::Path,
        read: impl FnOnce(&std::path::Path, Option<&volar_io::avl::AvlFile>) -> T,
    ) -> T {
        let model = self.side_model(side);
        let model = model.and_then(|(_, text)| volar_io::avl::parse_avl(&text).ok());
        read(
            side.parent().unwrap_or(std::path::Path::new("")),
            model.as_ref(),
        )
    }

    /// The answer to `volar/renamedNames` (T3507); `None` for parameters that
    /// are not its own.
    fn renamed_names(&self, params: &serde_json::Value) -> Option<serde_json::Value> {
        let path = |v: &serde_json::Value| {
            let uri: Uri = serde_json::from_value(v.clone()).ok()?;
            diagnostics::uri_to_path(&uri)
        };
        let file = path(&params["textDocument"]["uri"])?;
        let text = params["text"].as_str()?;
        let files = params["files"].as_array()?.iter();
        let files = files.map(|f| Some((path(&f["from"])?, path(&f["to"])?)));
        let files = files.collect::<Option<Vec<_>>>()?;
        let kind = file.extension()?.to_str()?.to_ascii_lowercase();
        match kind.as_str() {
            "avl" => {
                let names = renames::Names::Avl(text);
                Some(renames::renamed_names(&names, &file, &files))
            }
            "polars" => Some(self.with_side_model(&file, |_, model| {
                let names = renames::Names::Polars(text, model);
                renames::renamed_names(&names, &file, &files)
            })),
            _ => None,
        }
    }

    /// T3066: the open documents of `languages` again.
    fn publish_all(&mut self, languages: &[&str]) {
        let open = self.documents.iter();
        let mut uris: Vec<Uri> = open
            .filter(|(_, (_, l))| languages.contains(&l.as_str()))
            .map(|(u, _)| u.clone())
            .collect();
        // T4013: in one order on every run, which the map does not have.
        uris.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for uri in &uris {
            self.publish(uri);
        }
    }

    /// Whether the open document `uri` is a model, whose side file in
    /// another editor then follows it (T3066).
    fn is_model(&self, uri: &Uri) -> bool {
        let document = self.documents.get(uri);
        document.is_some_and(|(_, language)| language == AVL_LANGUAGE)
    }

    fn clear(&mut self, uri: Uri) {
        self.send_diagnostics(uri, Vec::new(), None);
    }

    /// Handle one notification from the client.
    pub fn handle_notification(&mut self, n: Notification) {
        match n.method.as_str() {
            DidOpenTextDocument::METHOD => {
                if let Some(p) = params::<lsp_types::DidOpenTextDocumentParams>(&n) {
                    let d = p.text_document;
                    let uri = d.uri.clone();
                    self.documents
                        .insert(d.uri, (Document::new(d.text, d.version), d.language_id));
                    self.publish(&uri);
                    if self.is_model(&uri) {
                        self.publish_all(&[SIDE_LANGUAGE]);
                    }
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Some(p) = params::<lsp_types::DidChangeTextDocumentParams>(&n) {
                    let uri = p.text_document.uri;
                    let applied = self
                        .documents
                        .get_mut(&uri)
                        .map(|(doc, _)| doc.apply(&p.content_changes, p.text_document.version));
                    match applied {
                        Some(Ok(())) => {
                            self.publish(&uri);
                            if self.is_model(&uri) {
                                self.publish_all(&[SIDE_LANGUAGE]);
                            }
                        }
                        Some(Err(e)) => {
                            self.log(format!("ignored an edit to {}: {}", uri.as_str(), e.0));
                        }
                        None => {
                            self.log(format!(
                                "edit to a document that is not open: {}",
                                uri.as_str()
                            ));
                        }
                    }
                }
            }
            DidCloseTextDocument::METHOD => {
                if let Some(p) = params::<lsp_types::DidCloseTextDocumentParams>(&n)
                    && let Some((_, language)) = self.documents.remove(&p.text_document.uri)
                    && [
                        AVL_LANGUAGE,
                        MASS_LANGUAGE,
                        RUN_LANGUAGE,
                        SWEEP_LANGUAGE,
                        SIDE_LANGUAGE,
                    ]
                    .contains(&language.as_str())
                {
                    if self.checked.contains(&p.text_document.uri) {
                        self.publish_checked(&p.text_document.uri);
                    } else {
                        self.clear(p.text_document.uri);
                    }
                    if language == AVL_LANGUAGE {
                        self.publish_all(&[SIDE_LANGUAGE]);
                    }
                }
            }
            // T2383: a model, mass or run file changed on disk: the open
            // sweep files' diagnostics and hints may read it. T2391: also
            // airfoil and body files (.dat), which .avl files read; T2994:
            // and the section polars' side files. T3066: those read the
            // models and the polar files.
            lsp_types::notification::DidChangeWatchedFiles::METHOD => {
                let changes = params::<lsp_types::DidChangeWatchedFilesParams>(&n);
                let changed = |ends: &[&str]| {
                    let uris = changes.iter().flat_map(|p| &p.changes);
                    let mut names = uris.map(|c| c.uri.as_str().to_ascii_lowercase());
                    names.any(|s| ends.iter().any(|e| s.ends_with(e)))
                };
                if changed(&[".avl", ".dat", ".csv", ".pol", ".txt"]) {
                    self.publish_all(&[SIDE_LANGUAGE]);
                }
                // T3233: a polar table marks the side files alone (a sweep
                // that runs writes its CSV again and again).
                let read = [".avl", ".dat", ".mass", ".run", ".polars", ".sweep.toml"];
                let all = changed(&read);
                if all || changed(&[".csv", ".pol", ".txt"]) {
                    for uri in self.checked.clone() {
                        let path = diagnostics::uri_to_path(&uri);
                        if all || path.is_some_and(|p| language_of(&p) == SIDE_LANGUAGE) {
                            self.publish_checked(&uri);
                        }
                    }
                }
                if changed(&[".avl", ".mass", ".run", ".dat", ".polars"]) {
                    // T2426: and .run files, whose marks read the model's controls.
                    self.publish_all(&[SWEEP_LANGUAGE, AVL_LANGUAGE, RUN_LANGUAGE]);
                    self.refresh_inlay_hints();
                }
            }
            // T2507: the client's settings, `{"volar": {...}}`, at the start
            // and whenever one changes.
            lsp_types::notification::DidChangeConfiguration::METHOD => {
                if let Some(p) = params::<lsp_types::DidChangeConfigurationParams>(&n) {
                    let on = p.settings["volar"]["startValueHints"] == true;
                    if on != self.start_value_hints {
                        self.start_value_hints = on;
                        self.refresh_inlay_hints();
                    }
                }
            }
            _ => {}
        }
    }

    /// Answer one request from the client (other than `initialize` and
    /// `shutdown`, which [`run()`] handles).
    pub fn handle_request(&mut self, r: Request) -> Response {
        let latin1 = self.asks_of_latin1_mass(&r);
        volar_io::text::with_latin1_widths(latin1, || self.answer(r))
    }

    /// T3196: whether `r` is about an open `.mass` file whose bytes, as the
    /// editor saves them, are Latin-1.
    fn asks_of_latin1_mass(&self, r: &Request) -> bool {
        let uri = r.params["textDocument"]["uri"].as_str();
        let Some(uri) = uri.and_then(|u| u.parse::<lsp_types::Uri>().ok()) else {
            return false;
        };
        let Some((doc, language)) = self.documents.get(&uri) else {
            return false;
        };
        language == MASS_LANGUAGE && !doc.text().is_ascii() && {
            let bytes =
                diagnostics::load_bytes(doc.text(), diagnostics::uri_to_path(&uri).as_deref());
            volar_io::text::decode(&bytes).latin1
        }
    }

    fn answer(&mut self, r: Request) -> Response {
        use lsp_types::request::{DocumentSymbolRequest, Request as _};
        if r.method == DocumentSymbolRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::DocumentSymbolParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad documentSymbol parameters".to_string(),
                );
            };
            let symbols = match self.documents.get(&p.text_document.uri) {
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    outline::avl_symbols(doc.text())
                }
                // T2297: a sweep file's tables.
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    sweep::sweep_symbols(doc.text())
                }
                // T2439: a .mass file's unit lines and table rows.
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_symbols(doc.text())
                }
                // T2429: a .run file's run cases and their lines.
                Some((doc, language)) if language == RUN_LANGUAGE => run::run_symbols(doc.text()),
                // T3071: a side file's surfaces, sections and flap tables.
                Some((doc, language)) if language == SIDE_LANGUAGE => {
                    let symbols = diagnostics::uri_to_path(&p.text_document.uri).map(|side| {
                        self.with_side_model(&side, |_, model| {
                            side_file::side_symbols(doc.text(), model)
                        })
                    });
                    symbols.unwrap_or_else(|| side_file::side_symbols(doc.text(), None))
                }
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, lsp_types::DocumentSymbolResponse::Nested(symbols));
        }
        if r.method == lsp_types::request::HoverRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::HoverParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad hover parameters".to_string(),
                );
            };
            let tp = p.text_document_position_params;
            let hover = match self.documents.get(&tp.text_document.uri) {
                // T2395: with the file's path, for AFILE/BFILE files.
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    hover::avl_hover_at(doc.text(), path.as_deref(), tp.position)
                }
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_hover(doc.text(), tp.position)
                }
                // T2235: a Mach parameter's values line.
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    sweep::sweep_hover_at(doc.text(), path.as_deref(), tp.position)
                }
                // T2413: a run case's header line, with the model beside it.
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    run::run_case_hover_at(doc.text(), path.as_deref(), tp.position)
                        // T2417: or a constraint line's words.
                        .or_else(|| run::run_line_hover(doc.text(), tp.position))
                        // T2419: or a parameter line's words and unit.
                        .or_else(|| {
                            run::run_parameter_hover(doc.text(), path.as_deref(), tp.position)
                        })
                }
                // T3067: a polar file's name.
                Some((doc, language)) if language == SIDE_LANGUAGE => {
                    let side = diagnostics::uri_to_path(&tp.text_document.uri);
                    side.and_then(|side| {
                        self.with_side_model(&side, |dir, model| {
                            side_file::side_hover(doc.text(), dir, model, tp.position)
                        })
                    })
                }
                _ => None,
            };
            return Response::new_ok(r.id, hover);
        }
        if r.method == lsp_types::request::InlayHintRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::InlayHintParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad inlayHint parameters".to_string(),
                );
            };
            let hints = match self.documents.get(&p.text_document.uri) {
                // T2401: with the path, for AFILE/BFILE shapes.
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&p.text_document.uri);
                    hints::avl_inlay_hints_at(doc.text(), path.as_deref(), p.range)
                }
                // T2409: and the total mass and CG after the last row.
                // T2415: trim counts on the run case header lines.
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&p.text_document.uri);
                    let mut h = run::run_case_hints(doc.text(), path.as_deref(), p.range);
                    // T2432: and the unit AVL writes where a line has none.
                    h.extend(run::run_unit_hints(doc.text(), path.as_deref(), p.range));
                    // T2528: and SI values with a ft/slug .mass file.
                    h.extend(run::run_si_hints(doc.text(), path.as_deref(), p.range));
                    // T2507: and AVL's starting values, with the setting.
                    if let (true, Some(path)) = (self.start_value_hints, &path) {
                        h.extend(run::run_start_value_hints(doc.text(), path, p.range));
                    }
                    h
                }
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    let mut h = mass::mass_inlay_hints(doc.text(), p.range);
                    let total = mass::mass_total_hint(doc.text(), p.range);
                    h.extend(total.map(|h| {
                        // T3216: and the air's apparent mass, with a model.
                        let path = diagnostics::uri_to_path(&p.text_document.uri);
                        self.with_apparent_mass(h, doc.text(), path.as_deref())
                    }));
                    // T2457: the row count after each `*` and `+` line.
                    h.extend(mass::mass_factor_hints(doc.text(), p.range));
                    // T2513: SI values of named non-SI units.
                    h.extend(mass::mass_unit_si_hints(doc.text(), p.range));
                    // T2531: and of g and rho.
                    h.extend(mass::mass_g_rho_si_hints(doc.text(), p.range));
                    h
                }
                // T2324: point and value counts.
                // T2374: and the base run case's title.
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&p.text_document.uri);
                    sweep::sweep_inlay_hints_at(doc.text(), path.as_deref(), p.range)
                }
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, hints);
        }
        if r.method == lsp_types::request::DocumentLinkRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::DocumentLinkParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad documentLink parameters".to_string(),
                );
            };
            let uri = &p.text_document.uri;
            let links = match (self.documents.get(uri), diagnostics::uri_to_path(uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let dir = path.parent().unwrap_or(std::path::Path::new(""));
                    links::avl_links(doc.text(), dir)
                }
                // T2300: a sweep file's model, mass, run and CSV files.
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    let dir = path.parent().unwrap_or(std::path::Path::new(""));
                    sweep::sweep_links(doc.text(), dir)
                }
                // T3067: the polar files that a side file names.
                (Some((doc, language)), Some(side)) if language == SIDE_LANGUAGE => self
                    .with_side_model(&side, |dir, model| {
                        side_file::side_links(doc.text(), dir, model)
                    }),
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, links);
        }
        if r.method == lsp_types::request::FoldingRangeRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::FoldingRangeParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad foldingRange parameters".to_string(),
                );
            };
            let folds = match self.documents.get(&p.text_document.uri) {
                Some((doc, language)) if language == AVL_LANGUAGE => links::avl_folding(doc.text()),
                // T2299: a sweep file's tables.
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    sweep::sweep_folding(doc.text())
                }
                // T2430: each run case of a .run file.
                Some((doc, language)) if language == RUN_LANGUAGE => run::run_folding(doc.text()),
                // T2459: a .mass file's `*` blocks and comment runs.
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_folding(doc.text())
                }
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, folds);
        }
        if r.method == lsp_types::request::CodeActionRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::CodeActionParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad codeAction parameters".to_string(),
                );
            };
            let uri = &p.text_document.uri;
            let actions: Vec<lsp_types::CodeActionOrCommand> = match self.documents.get(uri) {
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    let path = diagnostics::uri_to_path(uri);
                    let fixes = |text: &str, first, last| {
                        sweep::sweep_fixes(text, uri, path.as_deref(), first, last)
                    };
                    let own = fixes(doc.text(), p.range.start.line, p.range.end.line);
                    // T3083: and every sure one at once.
                    let all = fix_all::actions(
                        doc.text(),
                        uri,
                        (&own, p.context.only.as_deref()),
                        |text| fixes(text, 0, u32::MAX),
                        // A name put right that stands there already.
                        |old, new| {
                            let reads = |text| volar_io::sweep::parse_sweep(text).is_ok();
                            reads(old) && !reads(new)
                        },
                    );
                    own.into_iter()
                        .chain(all)
                        // T3330: and what the base run case leaves out.
                        .chain(sweep::sweep_fill_left_out(
                            doc.text(),
                            path.as_deref(),
                            |run| {
                                let is = |uri: &Uri| {
                                    diagnostics::uri_to_path(uri)
                                        .is_some_and(|p| same_path(&p, run))
                                };
                                (self.documents.iter())
                                    .find(|(uri, _)| is(uri))
                                    .map(|(uri, (doc, _))| (uri.clone(), doc.text().to_string()))
                            },
                            (p.range.start.line, p.range.end.line),
                        ))
                        .map(lsp_types::CodeActionOrCommand::CodeAction)
                        .collect()
                }
                // T2446: a short .mass row padded with AVL's zeros.
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_pad_fixes(doc.text(), uri, (p.range.start.line, p.range.end.line))
                        .into_iter()
                        // T2452: and a repeated parameter's dropped line removed.
                        .chain(mass::mass_repeat_fixes(
                            doc.text(),
                            uri,
                            (p.range.start.line, p.range.end.line),
                        ))
                        // T2536: and a unit line's value/unit mix-up.
                        .chain(mass::unit_mixup_fixes(
                            doc.text(),
                            uri,
                            (p.range.start.line, p.range.end.line),
                        ))
                        // T3863: and the gravity and the density that it lacks.
                        .chain(mass::not_set_fixes(
                            doc.text(),
                            uri,
                            (p.range.start.line, p.range.end.line),
                        ))
                        .map(lsp_types::CodeActionOrCommand::CodeAction)
                        .collect()
                }
                // T2425: an unknown .run name to the nearest one AVL knows.
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    let path = diagnostics::uri_to_path(uri);
                    run::run_name_fixes(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        (p.range.start.line, p.range.end.line),
                    )
                    .into_iter()
                    // T3847: and the file that the names' other encoding is in.
                    .chain(run::run_save_as_utf8(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        (p.range.start.line, p.range.end.line),
                    ))
                    // T2491: and copying the case under the cursor.
                    .chain(run::run_copy_case(doc.text(), uri, p.range.start.line))
                    // T2494: and removing it.
                    .chain(run::run_remove_case(doc.text(), uri, p.range.start.line))
                    // T2497: and moving it up or down one place.
                    .chain(run::run_move_case(doc.text(), uri, p.range.start.line))
                    // T2499: and a constraint line back to AVL's default.
                    .chain(run::run_reset_constraint(
                        doc.text(),
                        uri,
                        p.range.start.line,
                    ))
                    // T2509: and the unit AVL writes on a line without one.
                    .chain(run::run_write_unit(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T2539: and a unit AVL writes differently.
                    .chain(run::run_fix_unit(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T3848: and what its modes need of the .mass file's.
                    .chain(run::run_fill_from_mass(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T3951: in every case of the file.
                    .chain(run::run_fill_all_from_mass(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T3956: or the .mass file's numbers in place of others.
                    .chain(run::run_take_masses(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T3320: and what a case leaves out of the .avl file's.
                    .chain(run::run_fill_left_out(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T3954: in every case of the file.
                    .chain(run::run_fill_all_left_out(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T3572: and the constraint lines that a case lacks.
                    .chain(run::run_add_constraints(
                        doc.text(),
                        uri,
                        path.as_deref(),
                        p.range.start.line,
                    ))
                    // T2542: and every unit, missing or differing.
                    .chain(run::run_write_avl_units(doc.text(), uri, path.as_deref()))
                    // T2511: and every missing unit at once.
                    .chain(run::run_write_all_units(doc.text(), uri, path.as_deref()))
                    // T2504: and a parameter line back to AVL's starting value.
                    .chain(path.as_deref().and_then(|path| {
                        run::run_reset_parameter(doc.text(), uri, path, p.range.start.line)
                    }))
                    .map(lsp_types::CodeActionOrCommand::CodeAction)
                    .collect()
                }
                // T3070: a side file's nearly right names, and deflections.
                Some((doc, language)) if language == SIDE_LANGUAGE => {
                    let side = diagnostics::uri_to_path(uri);
                    let fixes = side.map(|side| {
                        self.with_side_model(&side, |dir, model| {
                            let lines = (p.range.start.line, p.range.end.line);
                            let of = |text: &str, lines| {
                                side_file::side_fixes(text, uri, dir, model, lines)
                            };
                            let mut own = of(doc.text(), lines);
                            // T3083: and every sure one at once.
                            own.extend(fix_all::actions(
                                doc.text(),
                                uri,
                                (&own, p.context.only.as_deref()),
                                |text| of(text, (0, u32::MAX)),
                                |_, _| false,
                            ));
                            own
                        })
                    });
                    let fixes = fixes.unwrap_or_default().into_iter();
                    fixes
                        .map(lsp_types::CodeActionOrCommand::CodeAction)
                        .collect()
                }
                // T2399: a missing AFILE/BFILE name to the nearest .dat file.
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    match diagnostics::uri_to_path(uri) {
                        Some(path) => {
                            let dir = path.parent().unwrap_or(std::path::Path::new(""));
                            let published = diagnostics::avl_diagnostics(doc.text(), Some(&path));
                            links::avl_file_fixes(
                                doc.text(),
                                uri,
                                dir,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            )
                            .into_iter()
                            // T2577: a 5-digit NACA section as an AFILE.
                            .chain(links::naca_fixes(
                                doc.text(),
                                uri,
                                dir,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T3014: the CORE line that a wake's note names.
                            .chain(cores::core_fix(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T3964: one component for surfaces that meet.
                            .chain(split_wings::split_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T3973: more strips for the wide ones at a joint.
                            .chain(split_wings::even_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T3646: a flat plate for the leftover points.
                            .chain(bare_sections::leftover_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T3821: surfaces and sections at one place.
                            .chain(same_place::place_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T3636: the airfoil of the section beside.
                            .chain(bare_sections::bare_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T4050: the wing's own area and span.
                            .chain(reference_size::reference_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            // T4047: the other half of a surface.
                            .chain(lone_halves::mirror_fixes(
                                doc.text(),
                                uri,
                                &path,
                                (p.range.start.line, p.range.end.line),
                                &published,
                            ))
                            .map(lsp_types::CodeActionOrCommand::CodeAction)
                            .collect()
                        }
                        None => Vec::new(),
                    }
                }
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, actions);
        }
        if r.method == lsp_types::request::Completion::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::CompletionParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad completion parameters".to_string(),
                );
            };
            let tp = p.text_document_position;
            let items = match self.documents.get(&tp.text_document.uri) {
                // T2397: with the path, for AFILE/BFILE file names.
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    completion::avl_completion_at(doc.text(), path.as_deref(), tp.position)
                }
                // T2444: a .mass file's missing parameter lines.
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_completion(doc.text(), tp.position)
                }
                // T2422: a .run constraint line's constraint names.
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    run::run_constraint_completion(doc.text(), path.as_deref(), tp.position)
                }
                // T3063: a side file's surfaces, sections and polar files.
                Some((doc, language)) if language == SIDE_LANGUAGE => {
                    let side = diagnostics::uri_to_path(&tp.text_document.uri);
                    let items = side.map(|side| {
                        self.with_side_model(&side, |dir, model| {
                            side_file::side_completion(doc.text(), dir, model, tp.position)
                        })
                    });
                    items.unwrap_or_default()
                }
                // T2280: the names a sweep parameter's path may take.
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    let mut items =
                        sweep::sweep_path_completion(doc.text(), path.as_deref(), tp.position);
                    // T2287: or a key at the start of the line.
                    if items.is_empty() {
                        items = sweep::sweep_key_completion(doc.text(), tp.position);
                    }
                    // T2288: or a sampling name.
                    if items.is_empty() {
                        items = sweep::sweep_sampling_completion(doc.text(), tp.position);
                    }
                    // T2289: or a category or class.
                    if items.is_empty() {
                        items = sweep::sweep_levels_completion(doc.text(), tp.position);
                    }
                    // T2302: or a model, mass or run file.
                    if items.is_empty() {
                        items =
                            sweep::sweep_file_completion(doc.text(), path.as_deref(), tp.position);
                    }
                    // T2612: each of these takes the place of the whole quoted value.
                    sweep::replace_quoted(doc.text(), tp.position, &mut items);
                    // T2338: or a run case.
                    if items.is_empty() {
                        items =
                            sweep::sweep_case_completion(doc.text(), path.as_deref(), tp.position);
                    }
                    items
                }
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, items);
        }
        if r.method == lsp_types::request::GotoDefinition::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::GotoDefinitionParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad definition parameters".to_string(),
                );
            };
            let tp = p.text_document_position_params;
            let found = match self.documents.get(&tp.text_document.uri) {
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    variables::definition(doc.text(), &tp.text_document.uri, tp.position)
                        .map(lsp_types::GotoDefinitionResponse::Scalar)
                }
                // T2466: a .run control name to its CONTROL lines in the .avl.
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&tp.text_document.uri);
                    run::run_definition(doc.text(), path.as_deref(), tp.position)
                }
                // T2462: a .mass row to the `*` and `+` lines applied to it.
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_definition(doc.text(), &tp.text_document.uri, tp.position)
                }
                // T3071: a side file's name to its place in the .avl.
                Some((doc, language)) if language == SIDE_LANGUAGE => {
                    let side = diagnostics::uri_to_path(&tp.text_document.uri);
                    side.and_then(|side| self.side_model(&side))
                        .map(|(path, text)| {
                            side_file::side_definition(doc.text(), (&path, &text), tp.position)
                        })
                        .filter(|found| !found.is_empty())
                        .map(lsp_types::GotoDefinitionResponse::Array)
                }
                _ => None,
            };
            return Response::new_ok(r.id, found);
        }
        if r.method == lsp_types::request::DocumentHighlightRequest::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::DocumentHighlightParams>(r.params)
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad documentHighlight parameters".to_string(),
                );
            };
            let tp = p.text_document_position_params;
            let found = match self.documents.get(&tp.text_document.uri) {
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    run::run_highlights(doc.text(), tp.position)
                }
                // T2485: a .mass label's rows, or a `*`/`+` line's rows.
                Some((doc, language)) if language == MASS_LANGUAGE => {
                    mass::mass_highlights(doc.text(), tp.position)
                }
                // T2483: an .avl CONTROL or DESIGN name's lines.
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    variables::highlights(doc.text(), tp.position)
                }
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, found);
        }
        if r.method == lsp_types::request::PrepareRenameRequest::METHOD {
            let Ok(tp) = serde_json::from_value::<lsp_types::TextDocumentPositionParams>(r.params)
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad prepareRename parameters".to_string(),
                );
            };
            let path = diagnostics::uri_to_path(&tp.text_document.uri);
            let found = match (self.documents.get(&tp.text_document.uri), path) {
                (Some((doc, language)), _) if language == AVL_LANGUAGE => {
                    run::control_name_range_in_avl(doc.text(), tp.position)
                        .or_else(|| variables::design_name_range(doc.text(), tp.position))
                }
                (Some((doc, language)), _)
                    if language == RUN_LANGUAGE
                        && run::run_title_range(doc.text(), tp.position).is_some() =>
                {
                    run::run_title_range(doc.text(), tp.position)
                }
                (Some((doc, language)), Some(path)) if language == RUN_LANGUAGE => {
                    let avl = volar_io::case::companion_path(&path, "avl");
                    self.text_at(&avl)
                        .and_then(|a| run::control_name_range_in_run(&a, doc.text(), tp.position))
                }
                // T3074: a control's name on a flap line of the side file.
                (Some((doc, language)), Some(path)) if language == SIDE_LANGUAGE => {
                    self.side_model(&path).and_then(|(_, model)| {
                        side_file::flap_name_at(doc.text(), &model, tp.position)
                    })
                }
                // T2487: a .mass row label.
                (Some((doc, language)), _) if language == MASS_LANGUAGE => {
                    mass::mass_label_range(doc.text(), tp.position)
                }
                // T2476: a sweep path naming a control or design.
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    sweep::sweep_rename_range(doc.text(), &path, tp.position, |p| self.text_at(p))
                }
                _ => None,
            };
            return Response::new_ok(r.id, found.map(lsp_types::PrepareRenameResponse::Range));
        }
        if r.method == lsp_types::request::Rename::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::RenameParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad rename parameters".to_string(),
                );
            };
            let tp = p.text_document_position;
            let Some((doc, language)) = self.documents.get(&tp.text_document.uri) else {
                return Response::new_ok(r.id, serde_json::Value::Null);
            };
            let Some(path) = diagnostics::uri_to_path(&tp.text_document.uri) else {
                return Response::new_ok(r.id, serde_json::Value::Null);
            };
            // The other file: its editor text when open, else the file on disk.
            let text_of = |p: &std::path::Path| self.text_at(p);
            // T2489: a run case title first.
            let title = (language == RUN_LANGUAGE)
                .then(|| {
                    let bytes = diagnostics::load_bytes(doc.text(), Some(&path));
                    run::run_title_rename(
                        doc.text(),
                        &tp.text_document.uri,
                        tp.position,
                        &p.new_name,
                        volar_io::text::decode(&bytes).latin1,
                    )
                })
                .and_then(Result::transpose);
            let found = if let Some(t) = title {
                Some(t.map(Some))
            } else if language == RUN_LANGUAGE {
                let avl = volar_io::case::companion_path(&path, "avl");
                let side = volar_io::case::companion_path(&path, "polars");
                text_of(&avl).map(|a| {
                    run::control_rename_from_run(
                        (&a, &avl),
                        (doc.text(), &path),
                        text_of(&side).as_deref().map(|t| (t, side.as_path())),
                        tp.position,
                        &p.new_name,
                    )
                })
            } else if language == SIDE_LANGUAGE {
                // T3074: a control's name on a flap line.
                self.side_model(&path).map(|(avl, text)| {
                    let run_path = volar_io::case::companion_path(&avl, "run");
                    side_file::side_rename(
                        (doc.text(), &path),
                        (&text, &avl),
                        text_of(&run_path)
                            .as_deref()
                            .map(|t| (t, run_path.as_path())),
                        tp.position,
                        &p.new_name,
                    )
                })
            } else if language == MASS_LANGUAGE {
                // T2487: a row label, on every row with it.
                Some(mass::mass_label_rename(
                    doc.text(),
                    &tp.text_document.uri,
                    tp.position,
                    &p.new_name,
                ))
            } else if language == SWEEP_LANGUAGE {
                // T2476: a sweep path naming a control or design.
                Some(sweep::sweep_rename(
                    doc.text(),
                    &path,
                    tp.position,
                    &p.new_name,
                    text_of,
                ))
            } else if language == AVL_LANGUAGE {
                let run_path = volar_io::case::companion_path(&path, "run");
                let run_text = text_of(&run_path);
                let side_path = volar_io::case::companion_path(&path, "polars");
                let side_text = text_of(&side_path);
                match run::control_rename_from_avl(
                    (doc.text(), &path),
                    run::Beside {
                        run: run_text.as_deref().map(|t| (t, run_path.as_path())),
                        polars: side_text.as_deref().map(|t| (t, side_path.as_path())),
                    },
                    tp.position,
                    &p.new_name,
                ) {
                    // T2474: not a control: a DESIGN name, in this file.
                    Ok(None) => Some(variables::design_rename(
                        doc.text(),
                        &tp.text_document.uri,
                        tp.position,
                        &p.new_name,
                    )),
                    other => Some(other),
                }
            } else {
                None
            };
            return match found {
                None | Some(Ok(None)) => Response::new_ok(r.id, serde_json::Value::Null),
                Some(Ok(Some(edit))) => Response::new_ok(r.id, edit),
                Some(Err(message)) => {
                    Response::new_err(r.id, ErrorCode::InvalidParams as i32, message)
                }
            };
        }
        if r.method == lsp_types::request::References::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::ReferenceParams>(r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad references parameters".to_string(),
                );
            };
            let tp = p.text_document_position;
            let found = match self.documents.get(&tp.text_document.uri) {
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    let mut found = variables::references(
                        doc.text(),
                        &tp.text_document.uri,
                        tp.position,
                        p.context.include_declaration,
                    );
                    // T2469: and a control's constraint lines in the .run beside it.
                    if let Some(path) = diagnostics::uri_to_path(&tp.text_document.uri) {
                        found.extend(run::control_uses_in_run(doc.text(), &path, tp.position));
                    }
                    found
                }
                // T2479: a .run control name: its CONTROL lines and .run lines.
                Some((doc, language)) if language == RUN_LANGUAGE => {
                    match diagnostics::uri_to_path(&tp.text_document.uri) {
                        Some(path) => run::run_control_references(
                            doc.text(),
                            &path,
                            tp.position,
                            p.context.include_declaration,
                        ),
                        None => Vec::new(),
                    }
                }
                // T2464: a .mass `*` or `+` line's rows.
                Some((doc, language)) if language == MASS_LANGUAGE => mass::mass_references(
                    doc.text(),
                    &tp.text_document.uri,
                    tp.position,
                    p.context.include_declaration,
                ),
                _ => Vec::new(),
            };
            return Response::new_ok(r.id, found);
        }
        if r.method == model::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/model parameters".to_string(),
                );
            };
            return match self.documents.get(&p.uri) {
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    let path = diagnostics::saved_path(&p.uri);
                    Response::new_ok(r.id, model::avl_model(doc.text(), path.as_deref()))
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == geometry::METHOD || r.method == geometry::ITEMS_METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    format!("bad {} parameters", r.method),
                );
            };
            return match self.documents.get(&p.uri) {
                Some((doc, language)) if language == AVL_LANGUAGE => {
                    let path = diagnostics::saved_path(&p.uri);
                    let answer = if r.method == geometry::METHOD {
                        geometry::avl_geometry
                    } else {
                        geometry::avl_geometry_items
                    };
                    Response::new_ok(r.id, answer(doc.text(), path.as_deref()))
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == run::METHOD {
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let case = r.params.get("case").and_then(serde_json::Value::as_u64);
            // `derivatives` and `modes` are optional: absent means false.
            let derivatives = r
                .params
                .get("derivatives")
                .map_or(Some(false), serde_json::Value::as_bool);
            let modes = r
                .params
                .get("modes")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T1691: `elements`, optional, adds each strip's Delta Cp.
            let elements = r
                .params
                .get("elements")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T2694: `forces`, optional, adds each vortex's force to them.
            let forces = r
                .params
                .get("forces")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T3250: `downwash`, optional, the flow by its source.
            let downwash = r
                .params
                .get("downwash")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T3298: `fresh`, optional, the modes with `volar modes --fresh`.
            let fresh = fresh_param(&r.params);
            // T3647: `pressures`, optional, those on both sides.
            let pressures = r
                .params
                .get("pressures")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T1630: `trimCl`, a finite number, trims alpha to that CL.
            let trim_cl = match r.params.get("trimCl") {
                None => Some(None),
                Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some),
            };
            // T1648: `trimVelocity`, a positive finite number, trims for
            // level flight at that velocity; `zeroMoments` names controls
            // trimmed to zero Cm, Cl or Cn.
            let trim_velocity = match r.params.get("trimVelocity") {
                None => Some(None),
                Some(v) => v.as_f64().filter(|x| x.is_finite() && *x > 0.0).map(Some),
            };
            // T3895: `trimLoadFactor`, a finite number, trims for a pull-up
            // with the lift at that many times the weight.
            let trim_load_factor = match r.params.get("trimLoadFactor") {
                None => Some(None),
                Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some),
            };
            // T3316: `trimCg`, a finite number, puts the center of gravity
            // at that x.
            let trim_cg = match r.params.get("trimCg") {
                None => Some(None),
                Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some),
            };
            // T3914: `trimStaticMargin`, a finite number, puts it at that
            // static margin, in percent of Cref.
            let trim_static_margin = match r.params.get("trimStaticMargin") {
                None => Some(None),
                Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some),
            };
            let zero_moments = match r.params.get("zeroMoments") {
                None => Some(run::ZeroMoments::default()),
                Some(v) => zero_moments(v),
            };
            // T1890: `conditions`, optional, adds `--conditions` to `volar modes`.
            let conditions = r
                .params
                .get("conditions")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T1907: `levels`, a MIL-F-8785C category and class such as
            // "A,IIL", passes `--levels` to `volar modes`.
            let levels = run::levels_param(&r.params);
            // T2827: `convergence`, optional, adds `volar solve --convergence`'s
            // estimate of the mesh error (`volar trim`'s with a trim, T3205).
            let convergence = r
                .params
                .get("convergence")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T3245: `wholeAngles`, optional, adds `volar trim --whole-angles`'s
            // trim with the controls turned by their whole angles.
            let whole_angles = r
                .params
                .get("wholeAngles")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T2671: `shear`, optional, adds `volar shear --torsion`.
            let shear = r
                .params
                .get("shear")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T2676: `criticalMach`, optional, adds `--critical-mach` to the
            // solve or trim, for the strips' critical Mach numbers.
            let critical_mach = r
                .params
                .get("criticalMach")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T2944: `technologyFactor`, optional, is their `--kappa`.
            let technology_factor = match r.params.get("technologyFactor") {
                None => Some(None),
                Some(v) => v.as_f64().filter(|x| x.is_finite() && *x > 0.0).map(Some),
            };
            // T3002: `sectionPolars`, optional, adds `--polars` when a
            // NAME.polars lies beside the file.
            let section_polars = r
                .params
                .get("sectionPolars")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T3643: `decamber`, optional, adds `volar solve --decamber`'s
            // strips on those polars, carried on where they end too early
            // (T3658).
            let decamber = r
                .params
                .get("decamber")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T3179: `forceOptions`, optional: AVL's force options.
            let force_options = run::force_options(r.params.get("forceOptions"));
            // T3271: `eig`, optional, the file for the modes' eigenvalues.
            let eig = eig_file(&r.params);
            // T2961: `casesOf`, optional, another `.avl` file, whose run
            // cases this one flies when it has no `.run` file of its own.
            let cases_of = match r.params.get("casesOf") {
                None => Some(None),
                Some(v) => v
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .and_then(|u| diagnostics::uri_to_path(&u))
                    .map(Some),
            };
            let (
                Ok(p),
                Some(case @ 1..),
                Some(cases_of),
                Some(derivatives),
                Some(modes),
                Some(fresh),
                Some(elements),
                Some(forces),
                Some(downwash),
                Some(pressures),
                Some(trim_cl),
                Some(trim_velocity),
                Some(trim_load_factor),
                Some(trim_cg),
                Some(trim_static_margin),
                Some(zero_moments),
                Some(levels),
                Some(conditions),
                Some(convergence),
                Some(whole_angles),
                Some(shear),
                Some(critical_mach),
                Some(technology_factor),
                Some(section_polars),
                Some(decamber),
                Some(force_options),
                Some(eig),
            ) = (
                doc_id,
                case,
                cases_of,
                derivatives,
                modes,
                fresh,
                elements,
                forces,
                downwash,
                pressures,
                trim_cl,
                trim_velocity,
                trim_load_factor,
                trim_cg,
                trim_static_margin,
                zero_moments,
                levels,
                conditions,
                convergence,
                whole_angles,
                shear,
                critical_mach,
                technology_factor,
                section_polars,
                decamber,
                force_options,
                eig,
            )
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    RUN_PARAMS.to_string(),
                );
            };
            let mut opts = run::RunOptions {
                derivatives,
                modes,
                fresh,
                elements,
                forces,
                trim_cl,
                trim_velocity,
                trim_load_factor,
                trim_cg,
                trim_static_margin,
                zero_moments,
                levels,
                conditions,
                eig: eig.map(str::to_string),
                convergence,
                whole_angles,
                shear,
                critical_mach,
                technology_factor,
                section_polars,
                decamber,
                force_options,
                downwash,
                pressures,
                run_text: None,
                mass_text: None,
                run_file: None,
                mass_file: None,
            };
            if trim_cl.is_some() && (trim_velocity.is_some() || trim_load_factor.is_some())
                || trim_load_factor.is_some() && modes
                || trim_cg.is_some() && trim_static_margin.is_some()
                || (forces || downwash || pressures) && !elements
                || (opts.eig.is_some() || fresh) && !modes
                || technology_factor.is_some() && !critical_mach
                || decamber && !section_polars
            {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    RUN_PARAMS.to_string(),
                );
            }
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    // T1639: an open `.run` editor's text, saved or not.
                    let mut run_path = volar_io::case::companion_path(&path, "run");
                    // T1671: and an open `.mass` editor's.
                    let mut mass_path = volar_io::case::companion_path(&path, "mass");
                    // T2961: without a `.run` file, the other file's, and its
                    // `.mass` file when there is none here either.
                    let there = |s: &Server, p: &std::path::Path, language: &str| {
                        p.exists() || s.open_text(p, language).is_some()
                    };
                    if let Some(other) = cases_of
                        && !there(self, &run_path, RUN_LANGUAGE)
                    {
                        let theirs = volar_io::case::companion_path(&other, "run");
                        if there(self, &theirs, RUN_LANGUAGE) {
                            run_path = theirs;
                            opts.run_file = Some(run_path.clone());
                            let theirs = volar_io::case::companion_path(&other, "mass");
                            if !there(self, &mass_path, MASS_LANGUAGE)
                                && there(self, &theirs, MASS_LANGUAGE)
                            {
                                mass_path = theirs;
                                opts.mass_file = Some(mass_path.clone());
                            }
                        }
                    }
                    opts.run_text = self.open_text(&run_path, RUN_LANGUAGE).map(str::to_string);
                    opts.mass_text = self
                        .open_text(&mass_path, MASS_LANGUAGE)
                        .map(str::to_string);
                    Response::new_ok(
                        r.id,
                        run::run_case_opts(cli.as_deref(), &path, case as usize, doc.text(), opts),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == run::ROOTS_METHOD {
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            // T3005: `sectionPolars`, optional, as in `volar/run`.
            let section_polars = r
                .params
                .get("sectionPolars")
                .map_or(Some(false), serde_json::Value::as_bool);
            // T3179: and `forceOptions`.
            let force_options = run::force_options(r.params.get("forceOptions"));
            let (Ok(p), Some(section_polars), Some(force_options), Some(eig), Some(fresh)) = (
                doc_id,
                section_polars,
                force_options,
                eig_file(&r.params),
                fresh_param(&r.params),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/roots parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let run_path = volar_io::case::companion_path(&path, "run");
                    let mass_path = volar_io::case::companion_path(&path, "mass");
                    Response::new_ok(
                        r.id,
                        run::roots(
                            cli.as_deref(),
                            &path,
                            doc.text(),
                            self.open_text(&run_path, RUN_LANGUAGE),
                            self.open_text(&mass_path, MASS_LANGUAGE),
                            (section_polars, &force_options, fresh),
                            eig,
                        ),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        // T3284: `sweep` names what `volar locus` sweeps.
        if r.method == run::LOCUS_METHOD {
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let case = r.params.get("case").and_then(serde_json::Value::as_u64);
            let sweep = r.params.get("sweep").and_then(run::locus_args);
            let polars = r.params.get("sectionPolars");
            let polars = polars.map_or(Some(false), serde_json::Value::as_bool);
            let force_options = run::force_options(r.params.get("forceOptions"));
            let eig = eig_file(&r.params);
            // T3335: `levels`, as `volar/run` takes it.
            let levels = run::levels_param(&r.params);
            let (
                Ok(p),
                Some(case @ 1..),
                Some(sweep),
                Some(polars),
                Some(force_options),
                Some(eig),
                Some(levels),
            ) = (doc_id, case, sweep, polars, force_options, eig, levels)
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/locus parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let run_path = volar_io::case::companion_path(&path, "run");
                    let mass_path = volar_io::case::companion_path(&path, "mass");
                    Response::new_ok(
                        r.id,
                        run::locus(
                            cli.as_deref(),
                            &path,
                            (case as usize, &sweep, eig),
                            doc.text(),
                            self.open_text(&run_path, RUN_LANGUAGE),
                            self.open_text(&mass_path, MASS_LANGUAGE),
                            (polars, &force_options, levels.as_deref()),
                        ),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        // T3348, T3352: `input` names what moves, as the command's options do.
        if r.method == run::BODE_METHOD || r.method == run::RESPONSE_METHOD {
            let in_time = r.method == run::RESPONSE_METHOD;
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let case = r.params.get("case").and_then(serde_json::Value::as_u64);
            let input = r.params.get("input").and_then(if in_time {
                run::response_args
            } else {
                run::bode_args
            });
            let polars = r.params.get("sectionPolars");
            let polars = polars.map_or(Some(false), serde_json::Value::as_bool);
            let force_options = run::force_options(r.params.get("forceOptions"));
            let (Ok(p), Some(case @ 1..), Some(input), Some(polars), Some(force_options)) =
                (doc_id, case, input, polars, force_options)
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    format!("bad {} parameters", r.method),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let run_path = volar_io::case::companion_path(&path, "run");
                    let mass_path = volar_io::case::companion_path(&path, "mass");
                    let answer = if in_time { run::response } else { run::bode };
                    Response::new_ok(
                        r.id,
                        answer(
                            cli.as_deref(),
                            &path,
                            (case as usize, &input),
                            doc.text(),
                            self.open_text(&run_path, RUN_LANGUAGE),
                            self.open_text(&mass_path, MASS_LANGUAGE),
                            (polars, &force_options),
                        ),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        // T3009: `alphas` is `volar stall --alpha`'s text.
        if r.method == run::STALL_METHOD {
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let case = r.params.get("case").and_then(serde_json::Value::as_u64);
            let alphas = r.params.get("alphas").and_then(|a| a.as_str());
            let flag = |key| {
                let given = r.params.get(key);
                given.map_or(Some(false), serde_json::Value::as_bool)
            };
            // T3466: with the polars carried on, T3489: the largest lift refined.
            // T3727: the lower plot's numbers: roll damping, a dropped wing's
            // roll and the drag of the wake.
            // T3987: and with that the speed and the sink rate of each glide.
            let lower = ["damping", "autorotation", "inducedDrag", "speedPolar"].map(flag);
            let lower = match lower {
                [Some(a), Some(b), Some(c), Some(d)] => Some([a, b, c, d]),
                _ => None,
            };
            // T4008: and each angle's polars at its own speed.
            let sections = match ["extendPolars", "refine", "ownSpeed"].map(flag) {
                [Some(a), Some(b), Some(c)] => Some([a, b, c]),
                _ => None,
            };
            let rolls = lower.zip(sections);
            // T3451, T3456, T3058, T3751: a control's name, `volar stall
            // --cg`'s text, `--control`'s, `--at-cl`'s and `--at-speed`'s, or none.
            let text = |key| {
                let given = r.params.get(key);
                given.map_or(Some(None), |text| text.as_str().map(Some))
            };
            // T3980: and `--other-drag`'s.
            let texts = ["cmZero", "cg", "control", "atCl", "atSpeed", "otherDrag"].map(text);
            let texts = match texts {
                [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)] => Some([a, b, c, d, e, f]),
                _ => None,
            };
            let (
                Ok(p),
                Some(case @ 1..),
                Some(alphas),
                Some(section_polars),
                Some(rolls),
                Some(texts),
            ) = (doc_id, case, alphas, flag("sectionPolars"), rolls, texts)
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/stall parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let run_path = volar_io::case::companion_path(&path, "run");
                    let mass_path = volar_io::case::companion_path(&path, "mass");
                    Response::new_ok(
                        r.id,
                        run::stall(
                            cli.as_deref(),
                            &path,
                            (case as usize, alphas, section_polars),
                            rolls,
                            texts,
                            doc.text(),
                            self.open_text(&run_path, RUN_LANGUAGE),
                            self.open_text(&mass_path, MASS_LANGUAGE),
                        ),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        // T2855: `points` names the points, `state` is the shown run's result.
        if r.method == run::SURVEY_METHOD {
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let case = r.params.get("case").and_then(serde_json::Value::as_u64);
            let points = r.params.get("points").and_then(|p| p.as_str());
            let state = r.params.get("state").unwrap_or(&serde_json::Value::Null);
            let (Ok(p), Some(case @ 1..), Some(points), true) =
                (doc_id, case, points, state.is_null() || state.is_object())
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/survey parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let run_path = volar_io::case::companion_path(&path, "run");
                    let mass_path = volar_io::case::companion_path(&path, "mass");
                    Response::new_ok(
                        r.id,
                        run::survey(
                            cli.as_deref(),
                            &path,
                            (case as usize, points, state),
                            doc.text(),
                            self.open_text(&run_path, RUN_LANGUAGE),
                            self.open_text(&mass_path, MASS_LANGUAGE),
                        ),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == run::EIGENVALUES_METHOD {
            return match r.params.get("text").and_then(|t| t.as_str()) {
                Some(text) => Response::new_ok(r.id, run::eigenvalues(text)),
                None => Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/eigenvalues parameters".to_string(),
                ),
            };
        }
        if r.method == run::CASES_METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/runCases parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let run_path = volar_io::case::companion_path(&path, "run");
                    let run_text = self.open_text(&run_path, RUN_LANGUAGE);
                    Response::new_ok(r.id, run::run_cases(&path, doc.text(), run_text))
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == CHECK_METHOD {
            let uris = r.params.get("uris").cloned().unwrap_or_default();
            let Ok(uris) = serde_json::from_value::<Vec<Uri>>(uris) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/checkFiles parameters".to_string(),
                );
            };
            let answer = self.check_files(uris);
            return Response::new_ok(r.id, answer);
        }
        if r.method == sweep::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweep parameters".to_string(),
                );
            };
            return match self.documents.get(&p.uri) {
                Some((doc, language)) if language == SWEEP_LANGUAGE => Response::new_ok(
                    r.id,
                    sweep::sweep_form_at(doc.text(), diagnostics::uri_to_path(&p.uri).as_deref()),
                ),
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == sensitivities::METHOD {
            let doc = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let paths = r.params.get("paths").map_or(Ok(Vec::new()), |p| {
                serde_json::from_value::<Vec<String>>(p.clone())
            });
            let doubled = match r.params.get("doubled") {
                None => Some(false),
                Some(v) => v.as_bool(),
            };
            let (Ok(p), Ok(paths), Some(doubled)) = (doc, paths, doubled) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepSensitivities parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let (cli, text) = (cli.as_deref(), doc.text());
                    Response::new_ok(
                        r.id,
                        sensitivities::sweep_sensitivities(cli, text, &path, (&paths, doubled)),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == sweep::ROW_MODEL_METHOD {
            let doc = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let csv = r.params.get("csv").and_then(|v| v.as_str());
            let row = r.params.get("row").and_then(serde_json::Value::as_u64);
            let (Ok(p), Some(csv), Some(row)) = (doc, csv, row) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepRowModel parameters".to_string(),
                );
            };
            let path = diagnostics::uri_to_path(&p.uri);
            let row = usize::try_from(row).unwrap_or(usize::MAX);
            let answer = path.map(|path| sweep::sweep_row_model(&path, csv, row));
            return Response::new_ok(r.id, answer.unwrap_or_default());
        }
        if r.method == sweep::RERUN_METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepRerun parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    Response::new_ok(r.id, sweep::sweep_rerun(cli.as_deref(), doc.text(), &path))
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == sweep::FIRST_METHOD {
            let text = |key: &str| r.params.get(key).and_then(|v| v.as_str());
            let (Ok(p), Some(column), Some(value)) = (
                serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                    r.params.get("textDocument").cloned().unwrap_or_default(),
                ),
                text("column"),
                text("value"),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepFirst parameters".to_string(),
                );
            };
            let Some(kept) = sweep::conditions(&r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepFirst parameters".to_string(),
                );
            };
            let asked = (column, value, text("per"));
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    Response::new_ok(
                        r.id,
                        sweep::sweep_first(cli.as_deref(), doc.text(), &path, asked, &kept),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == sweep::BEST_METHOD {
            let text = |key: &str| r.params.get(key).and_then(serde_json::Value::as_str);
            let greatest = r
                .params
                .get("greatest")
                .map_or(Some(false), |v| v.as_bool());
            let (Ok(p), Some(column), Some(greatest)) = (
                serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                    r.params.get("textDocument").cloned().unwrap_or_default(),
                ),
                text("column"),
                greatest,
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepBest parameters".to_string(),
                );
            };
            let Some(kept) = sweep::conditions(&r.params) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepBest parameters".to_string(),
                );
            };
            let asked = (column, greatest, text("per"));
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    Response::new_ok(
                        r.id,
                        sweep::sweep_best(cli.as_deref(), doc.text(), &path, asked, &kept),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == sweep::SUMMARY_METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepSummary parameters".to_string(),
                );
            };
            return match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == SWEEP_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    Response::new_ok(
                        r.id,
                        sweep::sweep_summary(cli.as_deref(), doc.text(), &path),
                    )
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == stl::METHOD {
            let doc = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let (Ok(p), Some(flat)) = (
                doc,
                r.params
                    .get("flatThickness")
                    .map_or(Some(0.0), |v| v.as_f64()),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/stlFacts parameters".to_string(),
                );
            };
            let cli = self.cli.clone().unwrap_or_else(run::cli_path);
            let facts = diagnostics::uri_to_path(&p.uri).map_or(serde_json::Value::Null, |path| {
                stl::stl_facts(cli.as_deref(), &path, flat)
            });
            return Response::new_ok(r.id, facts);
        }
        if r.method == airfoil::METHOD {
            let doc = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let (Ok(p), Some(input)) = (doc, r.params.get("airfoil").and_then(|v| v.as_str()))
            else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/airfoil parameters".to_string(),
                );
            };
            let path = diagnostics::uri_to_path(&p.uri);
            let answer = path.map(|path| airfoil::airfoil(&path, input));
            return Response::new_ok(r.id, answer.unwrap_or_default());
        }
        // T3507: what a document says of files that get other names.
        if r.method == renames::METHOD {
            let answer = self.renamed_names(&r.params);
            let bad = "bad volar/renamedNames parameters";
            return match answer {
                Some(answer) => Response::new_ok(r.id, answer),
                None => Response::new_err(r.id, ErrorCode::InvalidParams as i32, bad.to_string()),
            };
        }
        // T3059: the NAME.polars started for a model.
        if r.method == side_file::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/polarsFile parameters".to_string(),
                );
            };
            let answer = match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    side_file::polars_file(&path, doc.text())
                }
                _ => serde_json::Value::Null,
            };
            return Response::new_ok(r.id, answer);
        }
        // T3871: the NAME.mass started for a model.
        if r.method == new_mass::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/massFile parameters".to_string(),
                );
            };
            let answer = match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == AVL_LANGUAGE => {
                    let run = self.text_at(&volar_io::case::companion_path(&path, "run"));
                    let unit = r.params.get("unit").and_then(|u| u.as_str());
                    new_mass::mass_file(&path, doc.text(), run.as_deref(), unit.unwrap_or("m"))
                }
                _ => serde_json::Value::Null,
            };
            return Response::new_ok(r.id, answer);
        }
        // T3240: a mass file's table with the air's apparent mass.
        if r.method == mass_table::METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/massTable parameters".to_string(),
                );
            };
            let answer = match (self.documents.get(&p.uri), diagnostics::uri_to_path(&p.uri)) {
                (Some((doc, language)), Some(path)) if language == MASS_LANGUAGE => {
                    let cli = self.cli.clone().unwrap_or_else(run::cli_path);
                    let model =
                        |m: &std::path::Path| self.open_text(m, AVL_LANGUAGE).map(str::to_owned);
                    mass_table::mass_table(cli.as_deref(), &path, doc.text(), model)
                }
                _ => serde_json::Value::Null,
            };
            return Response::new_ok(r.id, answer);
        }
        if r.method == sweep::POINTS_METHOD {
            let Ok(p) = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            ) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepPoints parameters".to_string(),
                );
            };
            return match self.documents.get(&p.uri) {
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    let path = diagnostics::uri_to_path(&p.uri);
                    Response::new_ok(r.id, sweep::sweep_points_at(doc.text(), path.as_deref()))
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        if r.method == sweep_edit::METHOD {
            let doc_id = serde_json::from_value::<lsp_types::TextDocumentIdentifier>(
                r.params.get("textDocument").cloned().unwrap_or_default(),
            );
            let change = serde_json::from_value::<sweep_edit::Change>(
                r.params.get("change").cloned().unwrap_or_default(),
            );
            let (Ok(p), Ok(change)) = (doc_id, change) else {
                return Response::new_err(
                    r.id,
                    ErrorCode::InvalidParams as i32,
                    "bad volar/sweepEdit parameters".to_string(),
                );
            };
            return match self.documents.get(&p.uri) {
                Some((doc, language)) if language == SWEEP_LANGUAGE => {
                    match sweep_edit::apply(doc.text(), &change) {
                        Ok(new) => {
                            let edits: Vec<_> = sweep_edit::minimal_edit(doc.text(), &new)
                                .into_iter()
                                .collect();
                            Response::new_ok(
                                r.id,
                                lsp_types::WorkspaceEdit {
                                    changes: Some(std::iter::once((p.uri, edits)).collect()),
                                    ..lsp_types::WorkspaceEdit::default()
                                },
                            )
                        }
                        Err(e) => Response::new_err(r.id, ErrorCode::RequestFailed as i32, e),
                    }
                }
                _ => Response::new_ok(r.id, serde_json::Value::Null),
            };
        }
        Response::new_err(
            r.id,
            ErrorCode::MethodNotFound as i32,
            format!("unknown request: {}", r.method),
        )
    }
}

fn params<P: serde::de::DeserializeOwned>(n: &Notification) -> Option<P> {
    serde_json::from_value(n.params.clone()).ok()
}

/// Run the server on a connection until the client shuts it down.
pub fn run(connection: &Connection) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_with(connection, Server::new())
}

/// [`run()`] with a server of the caller's, whose program is set.
pub fn run_with(
    connection: &Connection,
    mut server: Server,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (id, client) = connection.initialize_start()?;
    connection.initialize_finish(id, serde_json::to_value(initialize_result())?)?;
    // T2382: what the client supports (inlay hint refresh).
    if let Ok(p) = serde_json::from_value::<lsp_types::InitializeParams>(client) {
        server.set_client_capabilities(&p.capabilities);
    }
    // T3377, T3383: the answers that wait for the program.
    let mut jobs = program::Jobs::default();
    for msg in &connection.receiver {
        let mut response = None;
        match msg {
            Message::Request(r) => {
                if r.method == <lsp_types::request::Shutdown as lsp_types::request::Request>::METHOD
                {
                    jobs.end();
                }
                if connection.handle_shutdown(&r)? {
                    return Ok(());
                }
                let (minutes, waits) = (
                    r.method == sensitivities::METHOD,
                    program::runs_it(&r.method),
                );
                if minutes || waits {
                    // The documents as they are now: what comes later does
                    // not change the answer.
                    let mut then = server.clone();
                    let id = r.id.clone();
                    let answer = move || then.handle_request(r);
                    let sender = connection.sender.clone();
                    // An error is a client that is gone.
                    let send = move |m| drop(sender.send(m));
                    if minutes {
                        jobs.start(id, answer, send);
                    } else {
                        jobs.queue(id, answer, send);
                    }
                } else {
                    response = Some(server.handle_request(r));
                }
            }
            Message::Notification(n) if n.method == Cancel::METHOD => {
                if let Some(p) = params::<lsp_types::CancelParams>(&n) {
                    jobs.cancel(&match p.id {
                        lsp_types::NumberOrString::Number(id) => id.into(),
                        lsp_types::NumberOrString::String(id) => id.into(),
                    });
                }
            }
            Message::Notification(n) => server.handle_notification(n),
            Message::Response(_) => {}
        }
        for n in server.take_outbox() {
            connection.sender.send(Message::Notification(n))?;
        }
        // After the marks it queued (T3218): who has the answer has those.
        if let Some(r) = response {
            connection.sender.send(Message::Response(r))?;
        }
        for r in server.take_requests() {
            connection.sender.send(Message::Request(r))?;
        }
    }
    Ok(())
}

/// Whether `a` and `b` name the same file as the client spells paths:
/// compared by components, so `d:/x/v.run` from a URI equals the
/// `d:/x\v.run` that `companion_path` makes of it on Windows, where also
/// the drive letter comes in either case and names are not case sensitive.
pub fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    if cfg!(windows) {
        let lower =
            |p: &std::path::Path| std::path::PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(a).components().eq(lower(b).components())
    } else {
        a.components().eq(b.components())
    }
}

/// The optional `eig` of a request, a file's name (T3284, T3271): `None` for
/// anything else that is there.
fn eig_file(params: &serde_json::Value) -> Option<Option<&str>> {
    params
        .get("eig")
        .map_or(Some(None), |e| e.as_str().map(Some))
}

/// The optional `fresh` of a request, true or false (T3298): `None` for
/// anything else that is there.
fn fresh_param(params: &serde_json::Value) -> Option<bool> {
    params
        .get("fresh")
        .map_or(Some(false), serde_json::Value::as_bool)
}

/// `volar/run`'s `zeroMoments` (T1648): an object whose optional `cm`,
/// `roll` and `yaw` are lists of non-empty control names, and no other key;
/// `None` for anything else.
fn zero_moments(v: &serde_json::Value) -> Option<run::ZeroMoments> {
    let o = v.as_object()?;
    let names = |key: &str| -> Option<Vec<String>> {
        match o.get(key) {
            None => Some(Vec::new()),
            Some(list) => list
                .as_array()?
                .iter()
                .map(|n| {
                    n.as_str()
                        .filter(|n| !n.trim().is_empty())
                        .map(str::to_string)
                })
                .collect(),
        }
    };
    if o.keys()
        .any(|k| !["cm", "roll", "yaw"].contains(&k.as_str()))
    {
        return None;
    }
    Some(run::ZeroMoments {
        cm: names("cm")?,
        roll: names("roll")?,
        yaw: names("yaw")?,
    })
}

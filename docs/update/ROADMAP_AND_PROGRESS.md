# NIM-PROXY — RUST RECODE ROADMAP + PROGRESS

Stand: 2026-09-27
Projekt: /workspace/projects/nim-proxy
Diese Datei ist das verbindliche Agent-Handoff fuer die weitere Recode-Arbeit.

## 0. Zweck

Dieses Dokument verbindet Ist-Stand, Zielarchitektur, Vendor-Mapping,
Implementierungsreihenfolge, konkrete Tasks, DoD, Tests und Progress.

Die Vendor-Projekte sind ausschliesslich Ideen-/Verhaltensquellen.
KEIN Vendor-Code darf in Produktionscode kopiert, gewrapped oder als
Runtime-Abhaengigkeit eingebaut werden.

Ziel: native Rust-Implementierung im bestehenden nim-proxy Workspace.
Bestehender funktionierender Core bleibt erhalten und wird schrittweise
erweitert/refaktoriert. Kein Parallelprojekt neben nim-proxy.

## 1. Arbeitsregeln fuer jeden Agenten

1. Erst Ist-Code lesen, dann aendern. Keine Annahmen ueber Dateiinhalt.
2. Neue Anforderungen als Delta behandeln. Bereits erledigte Arbeit bleibt
   gueltig, solange kein echter Widerspruch nachgewiesen ist.
3. Vendoren nur als Referenz fuer Verhalten, Algorithmen und Ideen.
4. Keine Stub-Implementierungen, Fake-Daten oder README-only-Erledigung.
5. Jede Task braucht einen konkreten Testnachweis.
6. Kein Status "DONE" ohne ausgefuehrten passenden Test.
7. Kein bestehender Core darf fuer eine neue Funktion ohne Nachweis entfernt
   oder ersetzt werden.
8. Hot-Path bleibt deterministisch und moeglichst ohne externe Zusatzcalls.
9. API-/Wire-Contract bestehender /v1-Endpunkte nicht still veraendern.
10. Bei Unsicherheit: Code und Tests pruefen, nicht raten.

## 2. Verbindliche Scope-Grenzen

IN NIM-PROXY:
- HTTP/OpenAI-kompatibler Proxy
- Multi-Key Pool und Rate-Limit
- FIFO Dispatch und Concurrency Governor
- Model Registry / Model Prober
- Virtual/Semantic Model Routing
- Task-/Content-/Skill-Kontext fuer Routing
- Context Compression als kontrollierte Pipeline-Komponente
- Plugin Runtime und Registry
- Operator API, Config, Metrics, Dashboard

NICHT IN NIM-PROXY-HOTPATH:
- Repo-Auswahl und Agent-CLI-Ausfuehrung als eigener Agent-Orchestrator
- allgemeine Agenten-Workspaces
- persistentes Agent-Memory als Pflichtbestandteil jedes Requests
- Prompt Enhancement automatisch fuer jede Anfrage
- Skill-Marktplatz-UI als Voraussetzung fuer Routing

BKG-AF zustaendig:
- Repo-/Workspace-Auswahl
- Wahl der Agent-CLI
- Agent-Launch
- Tool-/Capability-Zusammenstellung
- Agent-spezifische Policies

## 3. Nachgewiesener Ist-Stand

Die bestehende App hat einen zentralen AppState mit Config, Key-Pool,
Dispatcher, HTTP-Client, Models-Cache, Governor, History, Prometheus,
Semantic Router und Router-Workflow.

Der bestehende Request-Pfad ist:
Client Auth -> Inflight -> Router-Workflow -> Dispatcher -> Pool ->
Governor -> NIM Upstream -> Streaming/Observation -> Metrics.

Der Workspace enthaelt aktuell diese Crates:
plugin-core
plugin-inhaltsdetektor
plugin-signale
plugin-kontextkompressor
plugin-rollout
plugin-workflow-router
plugin-workflow-memory
plugin-pack-verwaltung
plugin-guard-hook
plugin-session-banner
plugin-quota-monitor
plugin-bedrock-gateway
plugin-vertex-gateway
skill-router

### Nachweis 2026-09-27

cargo check --workspace:
PASS, exit 0.

cargo test -p skill-router:
PASS, 64 Tests bestanden, 0 fehlgeschlagen.

cargo test --workspace:
FAIL, weil die aktuelle E2E-Suite 22 Tests fehlschlagen.
Die Fehler betreffen u.a. Deadline-Verhalten, Streaming,
Retry-/Worker-Exhaustion, Usage-Injection, Model-Cache, Route-Contract,
Keyed-Mode und RPM-Live-Update.

Aktuelle Compiler-Warnung im nim-proxy Core:
src/router_workflow.rs Feld SignalAnalyse::reason_codes ist ungenutzt.

Wichtig:
Workspace-Build ist damit GRUEN.
Gesamtprodukt-QA ist NICHT GRUEN.

## 4. Vorhandene funktionale Basis — NICHT neu erfinden

src/pool.rs: Multi-Key Sliding-Window Lane-State.
src/dispatch.rs: FIFO Queue, Grant-Gap, Conversation-Affinity.
src/governor.rs: adaptive Modell-Concurrency.
src/auth.rs: Session-/Client-Key Auth.
src/settings.rs: validate -> persist -> runtime swap.
src/observation.rs: Usage/Streaming Observation.
src/history.rs: persistente Metrik-History.
src/proxy.rs: /v1/* Request- und Upstream-Pfad.
src/router.rs: Semantic Router.
src/router_workflow.rs: Guard/Task/Skill Workflow.
src/prober.rs: Modell-Discovery und Router-Rebuild.

Diese Komponenten bilden die tragende Infrastruktur.
Neue Recode-Features werden daran angeschlossen, nicht daneben gebaut.

## 5. Bereits erledigter Recode-Baustein: skill-router

crates/skill-router ist aktuell real implementiert und getestet.

Enthaltene Module:
- ccr.rs
- keyword.rs
- content_detector.rs
- task_signal.rs
- guard.rs
- skill_index.rs
- prompt_enhancer.rs
- pipeline.rs
- lib.rs

Abgedeckte Konzepte:
- CCR-/Cache-Mechanik
- Importance-/Keyword-Signale
- 7 Content-Typen
- Task-Signal-Analyse mit Negation und Multi-Stage
- Fail-closed Guard
- FTS5 Skill Index
- Provider-Abstraktion fuer Enhancement
- Pipeline-Orchestrierung

Die 64 Tests sind ein Modulnachweis, aber noch kein Beweis fuer die
Integration in den Live-Proxy. Integration wird separat als Milestone
behandelt.

## 6. Vendor -> native Rust: verbindliches Mapping

AIForge -> Skill Retrieval/Ranking/Budget.
Nicht Python portieren.
Neue Rust API unter crates/skill-router bzw. spaeter dedizierten Skill-Modulen.

Workflow-skill-router -> Task Signals, Consent, Authority, Capabilities.
Bestehende Rust-Signal-/Routing-Teile erweitern, nicht doppelt bauen.

headroom -> Content Detection, CCR, Compression, Cache-Zonen.
Konkrete Rust-Mechaniken nur dort uebernehmen, wo sie zum Proxy-Kontext
passen. Compression darf nicht ungefragt den Original-Request zerstoeren.

anywhere-agents -> Packs, Drift, Guard-Ideen.
Runtime-Policy/Workspace-Komponenten, nicht Vendor-Dateien kopieren.

AgentRepoRouter -> Repo-/CLI-Entscheidungslogik.
Funktional in BKG-AF, nicht als Agent-Launcher im NIM Proxy.

skilldb -> FTS5/Skill-Katalog/Synchronisation.
Datenmodell und Suchidee uebernehmen; Import und Storage native Rust.

prompt-enhancer-cli -> Provider-Trait + Enhancement Engine.
Optionaler Transform-Layer, niemals ungefragt Bestandteil jedes Requests.

Wax -> gemeinsame Memory-/Recall-Idee.
Nicht in Proxy-Hotpath erzwingen. Linux-/Storage-Architektur getrennt
entscheiden und erst danach implementieren.

## 7. Zielarchitektur

Request
 -> Auth
 -> Admission/Inflight
 -> Routing Context Builder
    -> Guard
    -> Content Detection
    -> Task Signals
    -> Skill Hints
    -> optional Context Compression
 -> Semantic Decision
    -> Virtual Model Gate
    -> Vision Short-Circuit
    -> Prompt Cache
    -> Classifier
    -> Route Validation
    -> Fallback
 -> Queue / Pool / Governor
 -> Upstream
 -> Observation / Metrics

Control Plane getrennt davon:
Config + Plugin Registry + Model Registry + Skill Index + Operator API
+ Background Prober + optional Sync/Memory/Pack-Verwaltung.

## 8. Datenfluss-Invarianten

A. Auth kommt vor teuren Operationen.
B. Guard kann den Request fail-closed beenden.
C. Deterministische Analyse darf keinen Netzwerk-Call benoetigen.
D. Skill Hints sind Kontext, keine automatische Berechtigung.
E. Classifier darf nur aus registrierten Route Keys waehlen.
F. Unbekannter Route Key darf niemals direkt als Upstream Model-ID verwendet werden.
G. Fallback darf nur auf explizit konfigurierte/verifizierte Ziele zeigen.
H. Prompt Cache muss normalisierte Schluessel deterministisch bilden.
I. Fehler-/Fallback-Entscheidungen duerfen keinen schlechten Routingzustand
   dauerhaft als normalen Cache-Hit festschreiben.
J. Laufende Requests muessen bei Registry-Updates konsistent bleiben.
K. Config-Persistenz bleibt atomar: Disk zuerst erfolgreich, dann Runtime-Swap.
L. Metrics Labels bleiben bounded/sanitized.
M. Streaming darf nicht durch neue Analysekomponenten kaputtgehen.

## 9. Milestone-Roadmap

M0 — Ground Truth + Baseline
M1 — Core Stabilization
M2 — plugin-core Runtime-Contract
M3 — Routing Core Integration
M4 — Skill Router Integration
M5 — Context/Compression Integration
M6 — Model Registry + Dynamic Probing
M7 — Plugin Runtime + Operator API
M8 — optional Transform/Enhancement
M9 — BKG-AF Boundary / Agent Routing Interfaces
M10 — Production QA + Vendor Removal

Abhaengigkeiten:
M0 -> M1 -> M2 -> M3 -> M4 -> M5 -> M6 -> M7 -> M10
M8 haengt an M4 und darf parallel zu M5/M6 laufen.
M9 haengt an stabilen Routing-/Capability-Datenmodellen.

## 10. M0 — Ground Truth + Baseline

Status: IN ARBEIT / Baseline dokumentiert.

Tasks:
[ ] T0.1 aktuellen Git-Stand protokollieren.
[ ] T0.2 alle Workspace-Member erfassen.
[ ] T0.3 cargo check --workspace nach jeder grossen Integrationsstufe.
[ ] T0.4 cargo test -p skill-router als schneller Regressionsanker.
[ ] T0.5 bestehende E2E-Fehler einzeln katalogisieren.
[ ] T0.6 keine E2E-Fehler als "alte Tests" wegmarkieren ohne Ursachenanalyse.

DoD:
- reproduzierbarer Baseline-Check
- jede aktuelle Failure hat einen Task oder ist nachweislich nicht Scope

## 11. M1 — Core Stabilization

Status: REGRESSION / IN ARBEIT.

Ziel:
Bestehender Proxy-Core darf durch Recode nicht regressieren.

Tasks:
[ ] T1.1 E2E Failure buffered_request_times_out_on_hung_upstream untersuchen.
[ ] T1.2 E2E Failure saturation_fails_fast_with_504 untersuchen.
[ ] T1.3 E2E Failure overloaded_requests_are_shed_with_503 untersuchen.
[ ] T1.4 E2E Failure retry_after_is_honored_when_only_one_lane_exists untersuchen.
[ ] T1.5 Keyed-Mode Failure reproduzieren und Ursache beheben.
[ ] T1.6 Model-Catalog Cache Failure reproduzieren.
[ ] T1.7 Route-Contract Failure reproduzieren.
[ ] T1.8 RPM-Live-Update Failure reproduzieren.
[ ] T1.9 Concurrency/Worker-Exhaustion Failures reproduzieren.
[ ] T1.10 Streaming-Deadline/Idle-Timeout Failures reproduzieren.
[ ] T1.11 Usage-Injection Failure reproduzieren.
[ ] T1.12 bestehende Warning reason_codes beseitigen oder bewusst begruenden.

DoD:
- cargo test --workspace exit 0
- keine ungeplanten Wire-Contract-Aenderungen
- jede behobene Failure hat einen Regression-Test

## 12. M2 — plugin-core Runtime-Contract

Status: BUILD-GRUEN, Runtime-Integration OFFEN.

plugin-core ist vorhanden mit NimPlugin, PluginRegistry,
PluginGesundheit, Rollout-Kanal, Authority und Plugin-Kontext.

Tasks:
[ ] T2.1 Registry-Load/Unload Unit-Test vervollstaendigen.
[ ] T2.2 Snapshot Atomicity testen.
[ ] T2.3 Plugin Init Failure testen.
[ ] T2.4 Plugin Shutdown Failure darf Proxy-Shutdown nicht blockieren.
[ ] T2.5 Plugin Panic Isolation mit Test nachweisen.
[ ] T2.6 Plugin Timeout-Verhalten spezifizieren und testen.
[ ] T2.7 Registry Digest deterministisch testen.
[ ] T2.8 Runtime-Hooks definieren, bevor AppState integriert wird.

DoD:
- plugin-core API schriftlich stabilisiert
- alle Lifecycle-/Isolation-Invarianten getestet
- keine direkte Abhaengigkeit von AppState

## 13. M3 — Routing Core Integration

Status: TEILWEISE VORHANDEN, REFACTOR/CONVERGENCE OFFEN.

Ziel:
router.rs und router_workflow.rs werden nicht dupliziert.
Deterministische Analyse landet in einer gemeinsam genutzten Domain-Schicht.

Tasks:
[ ] T3.1 SignalAnalyse, PromptTyp, Action-Familien als klare Domain-Typen definieren.
[ ] T3.2 bestehende router_workflow.rs-Logik gegen skill-router abgleichen.
[ ] T3.3 Duplikate zwischen Root-Crate und skill-router dokumentieren.
[ ] T3.4 eine kanonische Quelle fuer Guard-Regeln festlegen.
[ ] T3.5 eine kanonische Quelle fuer Content-Type-Definitionen festlegen.
[ ] T3.6 eine kanonische Quelle fuer Task-Signale festlegen.
[ ] T3.7 Routing Context Builder einfuehren.
[ ] T3.8 bestehende RouterWorkflow::route() nur noch orchestrieren lassen.
[ ] T3.9 Route-Key Validierung strikt beibehalten.
[ ] T3.10 Cache-Hit / Fallback Semantik mit bestehenden Tests absichern.

DoD:
- keine semantisch doppelte Analyse in zwei verschiedenen Implementierungen
- bestehender VMR-Vertrag bleibt erhalten
- Unit + Integration Tests vorhanden

## 14. M4 — Skill Router Integration

Status: CRATE PASS, APP-INTEGRATION OFFEN.

Ziel:
crates/skill-router wird deterministischer Analyzer/Context Builder
fuer den bestehenden Semantic Router.

Tasks:
[ ] T4.1 Skill-Router als AppState-Komponente integrieren.
[ ] T4.2 Config fuer Skill Index und optional Enhancement einfuehren.
[ ] T4.3 Skill Index Lifecycle beim Startup definieren.
[ ] T4.4 fehlende Skill-DB darf Startup nicht brechen.
[ ] T4.5 Top-N Policy zentral konfigurieren, Default 3.
[ ] T4.6 Skill-Hints nur als Classifier-Kontext verwenden.
[ ] T4.7 Original-Upstream-Body darf keine internen Analysefelder enthalten.
[ ] T4.8 Router-Stats fuer Skill-Hints integrieren.
[ ] T4.9 API/Operator Endpoint fuer Status ohne Secrets.
[ ] T4.10 Live /v1 Test mit Mock-Upstream.

DoD:
- Request durchlaeuft Skill-Analyse im echten Proxy.
- echter HTTP-Request ueber volle Kette nachgewiesen.
- kein Skill-Hint veraendert ungefragt die Semantik des Original-Requests.

## 15. M5 — Context/Compression Integration

Status: CRATE-VORBEREITET, sichere Integration OFFEN.

Ziel:
headroom-Ideen als native Rust-Kompression, aber mit expliziten
Frozen-/Protected-Zones und klarer Trennung zwischen Routing- und Upstream-Context.

Tasks:
[ ] T5.1 Context Pipeline Contract definieren.
[ ] T5.2 ContentType aus Routing Context wiederverwenden.
[ ] T5.3 JSON Compression separat testen.
[ ] T5.4 Code Compression separat testen.
[ ] T5.5 Log/Build Output Compression separat testen.
[ ] T5.6 Plain Text/Prosa Compression separat testen.
[ ] T5.7 Cache-Control/Frozen-Zonen als strukturierte JSON-Baummerkmale behandeln.
[ ] T5.8 niemals Regex-only JSON-Parsing fuer Frozen-Zonen.
[ ] T5.9 Routing-Context darf aggressiver komprimieren als Upstream-Context.
[ ] T5.10 Feature Flag fuer Upstream Compression.
[ ] T5.11 Token-/Size-Observability vor/nach Compression.

DoD:
- Compression ist abschaltbar.
- unveraenderter Pass-through ist jederzeit moeglich.
- Cache-Zonen bleiben unveraendert.
- E2E Streaming bleibt gruen.

## 16. M6 — Model Registry + Prober

Status: BASIS VORHANDEN, ZIELSYSTEM OFFEN.

Der bestehende Prober entdeckt Modelle und kann Router/Workflow atomisch
neu bauen. Diese Mechanik wird zur stabilen Model Registry weiterentwickelt.

Tasks:
[ ] T6.1 ModelEntry um Capability-Metadaten erweitern, nur wenn noetig.
[ ] T6.2 Registry Snapshot statt verstreuter Runtime-Mutationen.
[ ] T6.3 Vision Capability eindeutig modellieren.
[ ] T6.4 Classifier Capability eindeutig modellieren.
[ ] T6.5 Fallback-Kandidaten pruefen.
[ ] T6.6 Prober Diffing testen.
[ ] T6.7 atomaren Router/Workflow Swap testen.
[ ] T6.8 Probe-Fehler duerfen funktionierende Registry nicht zerstoeren.
[ ] T6.9 Dashboard zeigt Probe-Zeitpunkt und Health, keine Secrets.

DoD:
- Modellliste kann sich waehrend Runtime aendern.
- laufende Requests bleiben konsistent.
- ungesunde Modelle werden nicht ungeprueft als Route verwendet.

## 17. M7 — Plugin Runtime + Operator API

Status: CRATES VORHANDEN, RUNTIME MOUNT OFFEN.

Tasks:
[ ] T7.1 Arc<PluginRegistry> in AppState.
[ ] T7.2 Startup Loader fuer erlaubte native Plugins.
[ ] T7.3 Plugin Rollout-Kanal anwenden.
[ ] T7.4 Plugin Health API.
[ ] T7.5 Plugin Digest API.
[ ] T7.6 Plugin Enable/Disable mit Auth und Audit.
[ ] T7.7 Proxy Middleware Hook vor Upstream.
[ ] T7.8 Proxy Middleware Hook nach Upstream/Observation.
[ ] T7.9 Timeout-Grenze fuer Plugin-Hotpath.
[ ] T7.10 Panic Isolation im echten Host testen.
[ ] T7.11 keine dynamische Fremdcode-Ausfuehrung ohne explizites Security Design.

DoD:
- Plugin kann geladen/entladen werden, ohne Prozessneustart falls Design dies erlaubt.
- Plugin-Fehler degradieren nur das Plugin.
- Core Proxy bleibt funktionsfaehig.

## 18. M8 — Prompt Enhancement

Status: KONZEPT VORHANDEN, BEWUSST NICHT AUTOMATISCH.

Der Enhancement-Layer kommt hinter eine explizite Policy.

Tasks:
[ ] T8.1 Enhancement als optionalen Transform definieren.
[ ] T8.2 Provider-Trait stabilisieren.
[ ] T8.3 OpenAI-kompatiblen Provider integrieren.
[ ] T8.4 Timeout und Failure Policy definieren.
[ ] T8.5 Original-Prompt bei Fehler unveraendert lassen.
[ ] T8.6 Enhancement nie als Security-Gate verwenden.
[ ] T8.7 Enhancement-Metriken getrennt vom normalen Routing messen.
[ ] T8.8 API/Config sichtbar machen.

DoD:
- Enhancement kann komplett deaktiviert werden.
- Fehler fuehren zu Pass-through oder explizitem Request-Fehler gemaess Policy.
- kein stilles Prompt-Rewriting ohne Konfiguration.

## 19. M9 — BKG-AF Boundary

Status: ARCHITEKTUR-GRENZE, NOCH KEINE IMPLEMENTIERUNG ERZWINGEN.

AgentRepoRouter wird funktional in BKG-AF nachgebaut,
nicht als NIM-Proxy-Agent-Launcher.

NIM-Proxy darf als Routing-Kontext liefern:
- erkannte Task-Familie
- Content-Type
- Capability-Hints
- optionale Skill-Hints
- Route-/Model-Kontext

BKG-AF entscheidet:
- Repo/Workspace
- Agent CLI
- Toolset
- Agent-Ausfuehrung

Tasks:
[ ] T9.1 neutrales Routing-Context Schema definieren.
[ ] T9.2 Repo-Hint als unverbindlichen Hinweis markieren.
[ ] T9.3 CLI-Auswahl aus Proxy-Code fernhalten.
[ ] T9.4 Capability Vocabulary gemeinsam definieren.
[ ] T9.5 Security-/Authority-Grenze zwischen Proxy und AF dokumentieren.

DoD:
- keine Agent-CLI-Execution im NIM-Proxy
- keine versteckte Cross-Repo-Aktion durch Proxy-Routing

## 20. M10 — Production QA + Vendor Removal

Status: OFFEN.

Tasks:
[ ] T10.1 cargo fmt --all -- --check
[ ] T10.2 cargo check --workspace --all-targets
[ ] T10.3 cargo test --workspace
[ ] T10.4 cargo clippy --workspace --all-targets --all-features -- -D warnings
[ ] T10.5 cargo doc --workspace --no-deps
[ ] T10.6 Security Review
[ ] T10.7 Performance Review
[ ] T10.8 Docker/CI Workspace Build pruefen
[ ] T10.9 Vendor-Verzeichnisse erst nach vollstaendiger Funktionsmigration entfernen
[ ] T10.10 Migration/Changelog aktualisieren
[ ] T10.11 Final Review mit HTTP-E2E-Nachweis

DoD:
- Workspace Tests gruen
- Clippy warnings-free
- Security Review abgeschlossen
- kein Runtime-Import aus vendor/
- Build funktioniert ohne vendor/

## 21. Konkrete Vendor-Funktionsmatrix

AIForge:
- Prompt Retrieval: M4
- Candidate Ranking: M4
- Dedup: M4/M10 je Umfang
- Token Budget: M4
- Injection: M4 als interner Routing Context

AgentRepoRouter:
- Keyword Routing: M3/M9
- Repo Mapping: M9/BKG-AF
- CLI Selection: M9/BKG-AF

Wax:
- Recall/Hybrid Search: separater Memory Track
- Broker: separater Service/Crate
- Apple-spezifische CoreML-Teile: NICHT direkt uebernehmen

Workflow-skill-router:
- Task Signals: M3/M4
- Consent/Authority: M7/M9
- Capability Discovery: M6/M9

anywhere-agents:
- Guard: M3/M4
- Packs/Drift: M7 oder Agent-Workspace-Layer

headroom:
- Content Detector: M3/M4
- CCR: M4
- Compression: M5
- Frozen Zones: M5

prompt-enhancer-cli:
- Provider Trait: M8
- Enhancement Engine: M8
- History/TUI: kein Proxy-Hotpath; separate Operator/CLI Entscheidung

skilldb:
- FTS5 Index: M4
- Sync: separater Control-Plane Task
- grosser Datensatz: nicht bei jedem Request komplett laden

## 22. Drift-Schutz fuer Agenten

Vor jeder Code-Aenderung:
1. relevante bestehende Datei lesen
2. direkt betroffene Tests lesen
3. Abhaengigkeiten pruefen
4. kleinste sinnvolle Delta-Aenderung bestimmen

Nach jeder Code-Aenderung:
1. formatieren
2. zielgenaue Tests ausfuehren
3. betroffenen Workspace testen
4. API Contract testen, falls Route/Wire betroffen
5. Progress erst danach aktualisieren

VERBOTEN:
- Annahmen ueber ungelesenen Code
- komplette Architektur-Neuschreibung wegen einer kleinen Anforderung
- parallele zweite Implementation derselben Funktion
- Vendor-Code kopieren
- Test auslassen und Task trotzdem abhaken
- Runtime-Erfolg aus Build-Erfolg ableiten
- alte Arbeiten ohne Nachweis erneut als TODO markieren

## 23. Status-Schluessel

TODO = noch nicht begonnen.
IN ARBEIT = aktiv bearbeitet, kein DoD.
BLOCKED = konkreter technischer Blocker ist benannt.
PASS = Test-/Nachweisziel erreicht, Integration kann trotzdem offen sein.
DONE = alle Task- und DoD-Nachweise vorhanden.
UNVERIFIED = Code vorhanden, aber benoetigter Runtime-Nachweis fehlt.
REGRESSION = vorher vorhandene Funktion ist nach einer Aenderung gebrochen.

## 24. Progress Log

### 2026-09-26
- Workspace-Root auf Cargo Workspace umgestellt.
- plugin-core Grundgeruest erstellt und anschliessend vervollstaendigt.
- diverse native Plugin-Crates angelegt.
- skill-router implementiert.
- Root-Dokumentation und Check-Artefakte angelegt.

### 2026-09-27 — verifiziert
- crates/plugin-core/src/{fehler,registry,typen}.rs sind vorhanden.
- cargo check --workspace exit 0.
- cargo test -p skill-router exit 0: 64 Tests.
- cargo test --workspace exit 101: 22 E2E-Failures.
- aktuelle Warning: SignalAnalyse::reason_codes dead code.
### Aktueller Milestone-Status
M0: IN ARBEIT
M1: REGRESSION / IN ARBEIT
M2: BUILD PASS, Runtime-Contract noch zu testen
M3: TEILWEISE VORHANDEN
M4: CRATE PASS, Integration OFFEN
M5: OFFEN
M6: TEILWEISE VORHANDEN
M7: OFFEN
M8: OFFEN
M9: ARCHITEKTUR-GRENZE
M10: OFFEN

## 25. Naechste Arbeitsreihenfolge

1. E2E-Regressionsblock M1 sauber aufloesen.
2. plugin-core Lifecycle-/Isolationstests abschliessen.
3. Routing-Implementierungen konvergieren lassen.
4. skill-router real in AppState/Proxy integrieren.
5. Erst danach Compression/Model Registry vertiefen.
6. Plugin Runtime anschliessen.
7. Enhancement und AF-Boundary getrennt behandeln.
8. Erst am Ende Vendor entfernen.

## 26. Abschlussregel

Ein Agent darf keinen Milestone auf DONE setzen, nur weil der Code kompiliert.

DONE bedeutet immer:
implementiert + passende Tests + relevante Integration +
Contract-Nachweis + dokumentierter Progress.

Bei Abweichungen zwischen Plan und Code gewinnt der tatsaechlich
verifizierte Codezustand. Danach muss diese Datei angepasst werden.
## 2026-09-27 DELTA — bkg-smart Model-Probe + Routing Context + Dashboard

Änderungen verifiziert im bestehenden Workspace:

1. Model-Probe Settings sind jetzt vollständig Teil von /api/config:
   - model_probe_enabled
   - model_probe_interval_seconds
   - model_probe_prompt
   - model_probe_timeout_seconds
   Dadurch kann das Settings-UI den tatsächlichen gespeicherten Zustand
   darstellen, statt nach jedem Refresh auf seinen alten Default zurückzufallen.

2. Speichern der Probe-Konfiguration weckt den Background-Prober sofort.
   Aktivieren bedeutet nicht mehr „erst beim nächsten 2-Stunden-Tick“.
   Die periodische Ausführung bleibt bestehen.

3. Model-Probe liefert Live-Zustand über /api/router/stats:
   - cycles_total
   - discovered
   - probed
   - responsive
   - failed
   - running
   - last_started
   - last_completed
   - last_duration_ms
   - last_error

4. Zusätzlich werden echte Prometheus-Metriken geschrieben:
   - nimproxy_model_probe_running
   - nimproxy_model_probe_discovered_models
   - nimproxy_model_probe_probed_models
   - nimproxy_model_probe_responsive_models
   - nimproxy_model_probe_failed_models
   - nimproxy_model_probe_cycles_total
   - nimproxy_model_probe_failures_total{reason=...}
   - nimproxy_model_probe_duration_seconds

5. Dashboard Overview zeigt jetzt unter den Router-Statistiken einen
   Probe-Health-Block mit Cycle-, Discovery-, Responsive-, Failed- und
   Running-Zustand sowie dem letzten Abschlusszeitpunkt.

6. Der vorhandene Router-Workflow-Context ist jetzt tatsächlich wirksam:
   x-nim-proxy-skill-context wird aus dem Workflow in den internen
   Classifier-Systemprompt übernommen.
   Dieser Kontext ist Teil des Routing-Cache-Schlüssels, damit eine
   veränderte Skill-/Situationsanalyse keinen alten Routing-Hit wiederverwendet.

7. x-nim-proxy-skill-context ist strikt classifier-intern.
   rewrite_model() entfernt das Feld vor dem tatsächlichen NIM-Upstream.
   Internes Routing-Metadatum wird damit nicht an gekaufte/echte Modelle
   weitergereicht.

8. bkg-smart-Kandidaten bleiben an die verifizierte Route-Tabelle gebunden.
   Der Background-Prober holt /v1/models, prueft die Antwort jedes Modells
   und schreibt nur responsive Auto-Probed-Modelle als Routing-Kandidaten.
   Nicht responsive Auto-Probed-Einträge werden beim naechsten erfolgreichen
   Probezyklus entfernt. Manuell konfigurierte Einträge bleiben explizit
   erhalten und sind damit weiterhin eine bewusste Operator-Konfiguration.

Verifizierter Nachweis 2026-09-27 nach diesen Änderungen:

- cargo fmt --all: PASS
- cargo check --workspace: PASS
- cargo test -p nim-proxy optional_sections_are_omitted_not_nulled: PASS
- cargo test -p nim-proxy ui_fixtures: PASS
- cargo test -p skill-router: PASS — 64 Tests
- bekannter bestehender Compiler-Warnhinweis bleibt:
  src/router_workflow.rs::SignalAnalyse::reason_codes wird noch nicht gelesen.
- vollständiges cargo test --workspace bleibt ein eigener M1-Reparaturblock;
  die zuvor dokumentierten E2E-Regressionen sind damit nicht automatisch gelöst.

### Nächster sinnvoller Verifikationspunkt

[ ] echten laufenden /v1/chat/completions Request mit model=bkg-smart gegen
    den konfigurierten Upstream ausführen.
[ ] dabei nachweisen: Task/Situation -> Skill Context -> Classifier ->
    verifizierter route_key -> echtes model_id.
[ ] zusätzlich prüfen, dass x-nim-proxy-skill-context im finalen Upstream-Body
    NICHT enthalten ist.
[ ] nach einem echten Probezyklus prüfen, dass /api/router/stats und das
    Dashboard exakt dieselben Responsive/Failed-Werte zeigen.

## Agent Tool/Message Protocol Guard — 2026-09-27

Diese Fehlerklasse ist kein Produktfeature, aber ein verbindliches
Handoff-Gate, weil sie Agentenlaeufe vor jeder Codearbeit abbrechen kann.

### Tool-Schema
Der Agent darf nur exakt die Tools verwenden, die der aktuelle Runtime-Turn
als verfuegbar meldet.

Bei find_files ist das Pflichtfeld pattern. Ein Aufruf ohne pattern ist
ungueltig. Keine erfundenen Aliasnamen oder abgeleiteten Toolnamen.

Vor jedem Tool-Call:
- exakten Toolnamen aus der aktuellen Allowlist verwenden
- alle Pflichtfelder gemaess aktuellem Tool-Schema setzen
- keine Channel-/Role-Marker an den Toolnamen anhaengen
- keine Protocol-Metadaten in Toolnamen einbauen

### Message-Header
Folgen wie <|channel|>commentary, <|start|>assistant und <|end|>
gehoeren nicht in Provider-visible message content oder Toolnamen.

Der Adapter muss diese Marker vor dem Provider-Request aus dem semantischen
Tool-/Message-Inhalt trennen.

Expliziter Regression-Fall:
Ein Modelloutput, der nach einem gueltigen Tool-Aufruf mit Transportmarkern
fortgesetzt wird, darf nicht unveraendert als normaler Provider-Message-Headerweitergereicht werden.

DoD fuer diesen Gate:
[ ] gueltiger find_files-Call mit pattern funktioniert.
[ ] ungueltiger Call ohne pattern wird vor Provider-Ausfuehrung abgefangen.
[ ] Channelmarker werden nicht in Provider-Text oder Toolnamen geleakt.
[ ] kompletter Agent-Run mit Tool-Call und anschliessender Antwort funktioniert.

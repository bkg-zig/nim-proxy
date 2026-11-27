# file.md — Alle Projektdateien erklärt

> **Für wen?**
> Für jeden der verstehen will, welche Datei in nim-proxy wofür zuständig ist,
> wie die Bausteine zusammenspielen, und welche Zeile genau was tut.
> Kein Vorwissen nötig.

---

## Das Grundprinzip in einem Satz

nim-proxy sitzt zwischen deinem KI-Agent (z.B. OpenCode, Codex) und NVIDIA NIM.
Er nimmt Anfragen entgegen, wartet wenn das Rate-Limit erreicht ist, verteilt
Last auf mehrere API-Keys, und leitet alles weiter — ohne dass der Client das merkt.

---

## Übersicht aller Quelldateien

```
src/
├── main.rs              Einstiegspunkt (5 Zeilen)
├── lib.rs               App-Start, AppState, Router-Aufbau
├── config.rs            Alle Konfigurationsstrukturen
├── routes.rs            Alle URL-Pfade als Konstanten + Tests
├── proxy.rs             Der eigentliche Request-Handler für /v1/*
├── pool.rs              API-Key-Pool mit Sliding-Window-Rate-Limiter
├── dispatch.rs          FIFO-Queue: wer bekommt wann einen Slot?
├── governor.rs          Modell-Druck-Regler bei Worker-Überlastung
├── auth.rs              Login, Sessions, Passwort-Hashing
├── settings.rs          Alle Einstellungen schreiben/lesen
├── observation.rs       Token-Zählung aus Antworten lesen
├── history.rs           Metriken-History (JSONL auf Disk)
├── presentation.rs      HTML-Seiten und Assets eingebettet
├── api.rs               OpenAPI-Definitionen und JSON-Typen
├── router.rs            Semantischer Modell-Router (LLM-Klassifizierer)
├── router_workflow.rs   GuardHook + Task-Analyse + Skill-Matching
├── prober.rs            Hintergrund-Task: welche Modelle antworten?
└── web/                 Dashboard HTML/JS/CSS (eingebettet)
```

---

## 1. `src/main.rs` — Der Startknopf

**Was macht es?**
Nichts außer `nim_proxy::run()` aufzurufen. Die echte App lebt in `lib.rs`,
damit Fuzz-Tests direkt auf die Interna zugreifen können ohne ein Binary zu bauen.

**Datei:** [`src/main.rs`](../src/main.rs)

| Zeile | Was passiert |
|---|---|
| 1–5 | `fn main()` → `nim_proxy::run()` — das war's |

---

## 2. `src/lib.rs` — Das Herz der App

**Was macht es?**
Alles was beim Start passiert: Konfiguration laden, HTTP-Server aufbauen,
Background-Tasks starten, alle URL-Routen registrieren.

**Datei:** [`src/lib.rs`](../src/lib.rs)

### AppState — der globale Zustand

Der `AppState` ist die Schaltzentrale. Jeder Request-Handler bekommt ihn
als Parameter und kann darüber auf alles zugreifen:

| Zeile | Feld | Was es speichert |
|---|---|---|
| 105 | `cfg` | Aktuelle Config-Momentaufnahme (schnell lesbar, atomar austauschbar) |
| 108 | `store` | Die gespeicherte Config-Datei (Schreib-Mutex) |
| 113 | `setup_required` | Ist noch kein Superuser angelegt? → Setup-Wizard offen |
| 115 | `pool` | Key-Pool mit allen API-Keys |
| 116 | `dispatch` | FIFO-Queue für Slot-Vergabe |
| 117 | `http` | Gemeinsamer HTTP-Client für Upstream-Calls |
| 118 | `models_cache` | Gecachte Modellliste von `/v1/models` |
| 124 | `admin` | Session + Throttle-Maschinerie für das Dashboard |
| 126 | `inflight` | Wie viele Requests gerade laufen (Schutz vor Memory-Flood) |
| 128 | `governor` | Modell-Druck-Regler |
| 129 | `history` | Metriken-History auf Disk |
| 131 | `prometheus` | Prometheus-Metriken Registry |
| 133 | `config_revision` | Versionszähler für Dashboard-Refreshes |
| 138 | `semantic_router` | Virtueller Modell-Router (optional) |
| 142 | `router_workflow` | GuardHook + Task-Analyse + Skill-Matching |

### Startup-Reihenfolge

| Zeile | Schritt |
|---|---|
| 666–670 | HTTP-Client bauen (10s Connect-Timeout, kein Gesamt-Timeout) |
| 674 | Semantischen Router aus Config bauen (oder `None` wenn deaktiviert) |
| 676–697 | `AppState` zusammenbauen |
| 699–710 | Skill-Router Pipeline initialisieren |
| 713 | Hintergrund-Prober starten (testet Modell-Verfügbarkeit) |
| 720–750 | Control-Plane-Routen registrieren (Dashboard, Settings) |
| 752–760 | Protected-Routen registrieren (Dashboard-Seiten, Metriken) |

### Konfigurations-Histogramm-Buckets

| Zeile | Metrik | Warum diese Buckets |
|---|---|---|
| 51 | `nimproxy_ttft_seconds` | Time-to-first-token: 0.05s–60s |
| 52 | `nimproxy_tokens_per_second` | Throughput: 1–320 tok/s |
| 53 | `nimproxy_queue_wait_seconds` | Wartezeit: 1ms–10min |
| 54 | `nimproxy_upstream_seconds` | Upstream-Latenz: 0.25s–300s |

---

## 3. `src/config.rs` — Alle Konfigurationsstrukturen

**Was macht es?**
Definiert alle Datentypen die in `config.json` gespeichert werden.
Alles was man im Dashboard einstellen kann, hat hier ein Feld.

**Datei:** [`src/config.rs`](../src/config.rs)

| Struct | Was es enthält |
|---|---|
| `StoredConfig` | Die Wurzel: alles was auf Disk liegt |
| `UpstreamCfg` | `base_url` von NVIDIA NIM |
| `NimKey` | `key`, `rpm`, `enabled` — ein einzelner API-Key |
| `RouterCfg` | Alle Router-Parameter (virtual_model_id, classifier_model, …) |
| `ModelEntry` | `route_key`, `model_id`, `description` — eine Router-Route |
| `User` | `username`, `password_hash`, `role` |
| `Role` | `Superuser` / `Admin` / `User` |

### RouterCfg im Detail

| Zeile | Feld | Standard | Bedeutung |
|---|---|---|---|
| 66 | `enabled` | `false` | Router ein/aus |
| 71 | `virtual_model_id` | `""` | Name den Clients ansprechen |
| 77 | `classifier_model` | `""` | Welches Modell klassifiziert |
| 80 | `vision_model` | `""` | Für Bild-Anfragen |
| 83 | `fallback_model` | `""` | Wenn alles fehlschlägt |
| 86 | `cache_ttl_seconds` | `300` | 5 Min Cache |
| 89 | `classifier_timeout_seconds` | `3.0` | Max Wartezeit |
| 92 | `chunk_size_chars` | ~2048 | Zeichen pro Chunk |
| 95 | `confidence_threshold` | `0.7` | Minimum-Konfidenz |
| 106 | `model_probe_enabled` | `true` | Auto-Discovery an |
| 109 | `model_probe_interval_seconds` | `7200` | Alle 2h prüfen |

---

## 4. `src/routes.rs` — Alle URL-Pfade

**Was macht es?**
Definiert jeden URL-Pfad als benannte Konstante. Kein Magic-String
irgendwo im Code — alle Routen stehen hier. Außerdem gibt es ein
Test-Inventar das prüft ob OpenAPI und Handler übereinstimmen.

**Datei:** [`src/routes.rs`](../src/routes.rs)

### Öffentliche Routen (ohne Login)

| Zeile | Pfad | Funktion |
|---|---|---|
| 45 | `/health` | Gesundheitsprüfung — immer `200 OK` |
| 46 | `/login` | Login-Seite (GET) und Login-Formular (POST) |
| 48 | `/setup` | Ersteinrichtung (nur vor Setup aktiv) |
| 10 | `/assets/public/*` | CSS, JS, Locale-Dateien ohne Login |

### Operator-Routen (Login erforderlich)

| Zeile | Pfad | Funktion |
|---|---|---|
| 7 | `/` | Dashboard (HTML) |
| 8 | `/dash` | Dashboard-Alias |
| 9 | `/metrics` | Prometheus-Metriken |
| 27 | `/api/dashboard` | Dashboard-Daten (JSON) |
| 28 | `/api/dashboard/now` | Live-Metriken |
| 29 | `/api/config` | Aktuelle Config lesen |

### Settings-Endpunkte (POST)

| Zeile | Pfad | Was man einstellen kann |
|---|---|---|
| 29 | `/api/settings/nim-keys` | API-Keys verwalten |
| 30 | `/api/settings/clients` | Client-Keys vergeben |
| 31 | `/api/settings/upstream` | NIM-URL ändern |
| 32 | `/api/settings/limits` | Rate-Limits |
| 33 | `/api/settings/server` | Server-Einstellungen |
| 40 | `/api/settings/router` | Virtuellen Modell-Router konfigurieren |

### Client-Route (API-Key erforderlich)

| Zeile | Pfad | Funktion |
|---|---|---|
| 50 | `/v1/{*path}` | Alles — wird an NIM weitergeleitet |

### Das Test-Inventar

| Zeile | Was geprüft wird |
|---|---|
| 460 | Genau 40 Routen insgesamt |
| 465 | Genau 10 Asset-Routen |
| 489 | Genau 10 "Always"-Routen (ohne Login erreichbar) |
| 497 | Genau 3 Pre-Setup-Routen |
| 505 | Genau 27 Post-Setup-Routen |
| 517–547 | Jede OpenAPI-Route stimmt mit ihrem Auth-Level überein |

---

## 5. `src/proxy.rs` — Der Request-Handler

**Was macht es?**
Empfängt jede `/v1/*` Anfrage, prüft Auth, wartet auf einen Rate-Limit-Slot,
schickt die Anfrage an NIM und leitet die Antwort (auch Streaming) zurück.

**Datei:** [`src/proxy.rs`](../src/proxy.rs)

### Der Hauptablauf

```
HTTP POST /v1/chat/completions
      │
      ├─ Client-Auth (API-Key)
      ├─ Inflight-Limit prüfen
      ├─ Router-Workflow (Guard → Task-Analyse → Skill → Modell-Wahl)
      ├─ Dispatcher.acquire() — warte auf Rate-Limit-Slot
      ├─ Governor.acquire() — warte auf Worker-Slot
      ├─ HTTP POST → NIM
      └─ Antwort streamen oder puffern
```

### Wichtige Zeilen

| Zeile | Was passiert |
|---|---|
| 40 | `MODEL_LABEL_CAP = 256` — max. unterschiedliche Modell-Labels für Metriken |
| 41 | `DEADLINE_HEADER` — Client kann max. Wartezeit per Header mitgeben |
| 511–543 | Router-Workflow aufrufen (Guard → 403, oder Body umschreiben) |
| 522 | RouterWorkflow aus State holen (O(1) Arc-Clone, kein Lock gehalten) |
| 525 | `wf.route(&body, path)` aufrufen |
| 531–538 | GuardHook blockiert → 403 JSON zurückgeben |
| 545–555 | Model-Label aus Body lesen für Metriken |

### Label-Sanitisierung

| Zeile | Was passiert |
|---|---|
| 77–84 | `sanitize_label()` — nur ASCII alphanumerisch + `./_-/:` erlaubt |
| | Kürzt auf 64 Zeichen — schützt Prometheus vor injection/flood |

---

## 6. `src/pool.rs` — API-Key-Pool

**Was macht es?**
Verwaltet alle NIM-API-Keys als "Lanes". Jede Lane hat ein eigenes
Sliding-Window-Rate-Limit. Der Pool vergibt Slots ohne je zu viele
gleichzeitige Anfragen zu erlauben.

**Datei:** [`src/pool.rs`](../src/pool.rs)

### Das Kern-Konzept

> NIM erlaubt ~40 Anfragen pro 60 Sekunden pro Key.
> Ein Token-Bucket würde einen Doppel-Burst erlauben.
> Ein Sliding Window passt genau zu NIMs Semantik.

| Zeile | Was passiert |
|---|---|
| 33 | `WINDOW = 61s` — ein Sekunde Puffer gegen Delivery-Jitter |
| 43–52 | `Lane` — ein Key mit seinem Zeitstempel-Ringpuffer und Cooldown |
| 69–80 | `Reservation` — entweder `Ready` (Slot bekommen) oder `Wait(Duration)` |

### Deaktivierte Keys als "State Carrier"

| Zeile | Was passiert |
|---|---|
| 12–17 | Deaktivierte Keys bleiben im Pool — sie behalten ihren Zeitfenster-Zustand |
| | Ohne das: disable → enable würde den Key mit frischem Fenster zurückbringen |
| | Das würde echte upstream-429s verursachen (vor dieser Lösung getestet) |

---

## 7. `src/dispatch.rs` — FIFO-Queue

**Was macht es?**
Stellt sicher dass Anfragen in der Reihenfolge bedient werden, in der sie ankamen.
Verhindert dass neue Anfragen alte "überholen" wenn das Rate-Limit ausgeschöpft ist.

**Datei:** [`src/dispatch.rs`](../src/dispatch.rs)

| Zeile | Was passiert |
|---|---|
| 26 | `GRANT_GAP = 25ms` — mindestens 25ms zwischen zwei Slot-Vergaben, verhindert Stampede |
| 30–34 | `Slot` — ein vergebener Slot mit Key und Pool-Referenz |
| 36–38 | `Dispatcher` — hält nur den Sender-Kanal zur Queue |
| 47–67 | `acquire(deadline, prefer)` — tritt der Queue bei, gibt `oneshot::Receiver` zurück |
| 57–66 | prefer = Konversations-Affinität: bevorzuge denselben Key wie vorher (SSE-Stickiness) |
| 69 | `run()` — der Queue-Loop: läuft als eigener Tokio-Task |
| 73–74 | Client ist weg während er wartete → Slot wird nicht vergeben |

---

## 8. `src/governor.rs` — Modell-Druck-Regler

**Was macht es?**
NIM hat neben dem RPM-Limit auch ein Worker-Concurrency-Limit pro Modell.
Wenn das ausgelastet ist, kommen `ResourceExhausted`-Fehler. Der Governor
erkennt das und drosselt die Concurrency automatisch.

**Datei:** [`src/governor.rs`](../src/governor.rs)

| Zeile | Was passiert |
|---|---|
| 43–45 | `is_worker_exhausted(body)` — erkennt den NIM-Fehler-String |
| 31 | `POLL = 250ms` — Wartezeit zwischen Retry-Versuchen |
| 34 | `EXHAUST_BACKOFF = 2s` — kurze Pause nach Erschöpfung |
| 36 | `GROW_INTERVAL = 60s` — +1 Concurrency pro stabiler Minute |
| 38 | `DISSOLVE_AFTER = 30min` — nach 30min ohne Fehler: kein Cap mehr |

### Adaptive Strategie

```
Worker-Fehler erkannt
  → Cap = aktuell-inflight / 2  (halbieren)
  → 2s Pause (Drain-Gap)
  → +1 pro 60s (Additive Increase)
  → nach 30min clean: Cap aufheben
```

---

## 9. `src/auth.rs` — Login und Sessions

**Was macht es?**
Schützt das Dashboard vor Fremdzugriff. Verwaltet Login-Sessions,
Passwort-Hashing und Session-Cookies.

**Datei:** [`src/auth.rs`](../src/auth.rs)

| Zeile | Was passiert |
|---|---|
| 29 | `COOKIE = "nimproxy_session"` — Cookie-Name |
| 30 | `SESSION_TTL_SECS = 43200` — Sessions laufen nach 12h ab |
| 35–37 | `ct_eq()` — Timing-sicherer Vergleich (verhindert Timing-Angriffe) |
| 46 | `PBKDF2_ITERS = 600_000` — OWASP-empfohlene Iterations-Zahl |
| 51–70 | `pbkdf2_sha256()` — Passwort-Hash nach RFC-Standard |
| 73–78 | `hash_password()` — Format: `pbkdf2-sha256$600000$<salt>$<hash>` |

### Wie ein Session-Token aufgebaut ist

Ein Token bindet drei Dinge:
1. **Ablaufzeit** — nach 12h ungültig
2. **Username** — wird bei jedem Request live in der Config nachgeschlagen (gelöschte User verlieren sofort ihre Session)
3. **Passwort-Fragment** — Passwort-Änderung macht alle offenen Sessions ungültig

---

## 10. `src/settings.rs` — Einstellungen schreiben

**Was macht es?**
Jeder POST auf `/api/settings/*` landet hier. Immer dasselbe Muster:
Kandidat bauen → validieren → auf Disk schreiben → Runtime-State tauschen.

**Datei:** [`src/settings.rs`](../src/settings.rs)

### Der commit()-Ablauf

| Zeile | Was passiert |
|---|---|
| 28–50 | `commit()` — die einzige Schreib-Funktion |
| 33 | `config::validate(&candidate)` — erst prüfen |
| 34 | `config::save(...)` — dann auf Disk schreiben |
| 36 | `state.cfg` tauschen (neue Runtime-Config) |
| 38–40 | `state.pool` neu bauen (Key-Zustände werden übertragen) |
| 41–45 | History-Retention anpassen wenn sich `history.days` änderte |
| 48 | `config_revision += 1` — Dashboard merkt Änderung |

### Wichtige Invariante

> Ein fehlgeschlagener Disk-Write ändert nichts. Die Runtime-Config
> wird erst getauscht wenn `save()` erfolgreich war.

---

## 11. `src/observation.rs` — Token-Zählung

**Was macht es?**
Liest aus der NIM-Antwort die Token-Zahlen (wie viele Tokens hat der
Prompt gebraucht? Wie viele hat die Antwort erzeugt?) und klassifiziert
sie für Metriken.

**Datei:** [`src/observation.rs`](../src/observation.rs)

| Zeile | Was passiert |
|---|---|
| 6–10 | `Observation` — vier Zustände: `Measured` (exakt), `Estimated`, `Unavailable`, `Invalid` |
| 14–20 | `UsageObservations` — alle Token-Felder in einem Struct |
| 38–67 | `usage_observation_metrics()` — wandelt Observations in Prometheus-Label-Strings um |

### Warum vier Zustände?

Nicht jedes Modell liefert exakte Token-Zahlen. Manche schätzen,
manche liefern gar nichts. Diese vier Zustände erlauben dem Dashboard
genau anzuzeigen woher die Zahl kommt.

---

## 12. `src/history.rs` — Metriken-History

**Was macht es?**
Schreibt regelmäßig Metriken-Snapshots in eine JSONL-Datei (`history-v1.jsonl`).
Das Dashboard kann damit Zeitreihen anzeigen auch nach Neustarts.

**Datei:** [`src/history.rs`](../src/history.rs)

| Zeile | Was passiert |
|---|---|
| 22 | `SAMPLE_SECS = 300` — alle 5 Minuten ein Snapshot |
| 23 | `MAX_EXPOSITION_LINE_BYTES = 1MB` — maximale Zeilengröße |
| 24 | `MAX_EXPOSITION_SERIES = 100_000` — max. Metriken pro Snapshot |
| 25 | `COMPACT_AFTER_EXPIRED_SAMPLES = 288` — Compaction nach 288 abgelaufenen Einträgen |

### History-Format

Jede Zeile in `history-v1.jsonl`:
- `boot`-Record beim Start (mit Versionsstempel)
- `state`-Records alle 5 Minuten (Zähler + Gauges + Capacity)
- `idle`-Checkpoints wenn nichts passiert

---

## 13. `src/presentation.rs` — Eingebettete HTML-Seiten

**Was macht es?**
Alle HTML/CSS/JS-Dateien werden beim Kompilieren ins Binary eingebettet
(`include_str!`). Kein Webserver, keine separaten Dateien nötig.

**Datei:** [`src/presentation.rs`](../src/presentation.rs)

| Zeile | Was eingebettet wird |
|---|---|
| 24 | `dashboard.html` — Das Operator-Dashboard |
| 25 | `login.html` — Die Login-Seite |
| 26 | `setup.html` — Der Setup-Wizard |
| 27 | `icons/nim-proxy.svg` — Das App-Icon |
| 28 | `locales/en-US.json` — Englische Texte |

### Locale-System

| Zeile | Was passiert |
|---|---|
| 33–36 | `INSTALLED_LOCALES` — die eine Quelle der Wahrheit für unterstützte Sprachen |
| 47–50 | `canonical_locale()` — prüft BCP 47 Format (z.B. `"en-US"`) |

---

## 14. `src/api.rs` — OpenAPI-Definitionen

**Was macht es?**
Definiert alle JSON-Typen die über die API gesendet/empfangen werden.
Generiert automatisch die OpenAPI-Spezifikation (`openapi.json`).

**Datei:** [`src/api.rs`](../src/api.rs)

Alle Response-Typen haben `#[derive(Serialize, ToSchema)]` —
damit erscheinen sie automatisch in der API-Dokumentation.

---

## 15. `src/router.rs` + `src/router_workflow.rs` — Virtueller Modell-Router

Vollständig dokumentiert in [`vendor/vmr.md`](../vendor/vmr.md).

Kurzzusammenfassung:

| Datei | Zuständigkeit |
|---|---|
| `router.rs` | SemanticRouter: Cache, Vision-Short-Circuit, LLM-Classifier, Fallback |
| `router_workflow.rs` | GuardHook, Task-Signal-Analyse, Skill-Matching, Anreicherung |

---

## 16. `src/prober.rs` — Hintergrund-Modell-Prober

**Was macht es?**
Läuft alle 2 Stunden, testet jeden Upstream-Endpunkt mit einem Minimal-Prompt,
und aktualisiert die Router-Tabelle automatisch.

**Datei:** [`src/prober.rs`](../src/prober.rs)

| Zeile | Was passiert |
|---|---|
| 3–11 | Dokumentation: 4 Schritte: Ping → Filter → Diff → Update |
| 40 | Liest `stored.router` aus Config |
| 70–72 | Wenn Router aktiv: `router.discover_models()` für Modell-Liste |
| 269–291 | Wenn neue Liste sich unterscheidet → Route-Tabelle updaten |
| 296–301 | Router + Workflow atomisch neu bauen und einsetzen |

---

## 17. `src/web/` — Dashboard-Quellen

**Was ist drin?**
Die Quelldateien für das Web-Interface. Werden beim Build eingebettet.

| Datei | Inhalt |
|---|---|
| `web/dashboard.html` | HTML-Skeleton des Dashboards |
| `web/dashboard.js` | Dashboard-Logik: Metriken laden, Charts, Settings |
| `web/settings.js` | Settings-Seite JavaScript |
| `web/login.html` | Login-Formular |
| `web/setup.html` | Ersteinrichtungs-Wizard |
| `web/locales/en-US.json` | Alle UI-Texte auf Englisch |

---

## Wie alles zusammenspielt — Ein vollständiger Request

**Anfrage:** `POST /v1/chat/completions` mit API-Key und Prompt

```
Client
  │
  │  HTTP POST /v1/chat/completions
  │  Authorization: Bearer <client-key>
  ↓
src/proxy.rs
  ├── Client-Key prüfen (gegen config.clients Map)
  ├── Inflight-Counter prüfen (gegen config.max_inflight)
  │
  ├── src/router_workflow.rs  ←── wenn router.enabled
  │     ├── GuardHook: Muster-Check → 403 wenn geblockt
  │     ├── Task-Signal-Analyse: plan/implement/test/document
  │     ├── Skill-Matching: max. 3 Skill-Hints
  │     └── SemanticRouter: model umschreiben
  │
  ├── src/dispatch.rs
  │     └── acquire(deadline) — FIFO-Queue, wartet auf Slot
  │
  ├── src/pool.rs
  │     └── reserve(prefer) — Sliding-Window-Check, API-Key wählen
  │
  ├── src/governor.rs
  │     └── acquire(model) — Worker-Concurrency-Check
  │
  ├── reqwest::Client → POST NIM
  │     (mit API-Key als Bearer-Token)
  │
  ├── Antwort: Streaming (SSE) oder gebuffert
  │     src/observation.rs: Token-Zahlen lesen
  │
  └── Metriken schreiben
        nimproxy_requests_total
        nimproxy_ttft_seconds
        nimproxy_tokens_per_second
        nimproxy_upstream_seconds
```

---

## Alle Metriken auf einen Blick

| Metrik | Was gemessen wird |
|---|---|
| `nimproxy_requests_total` | Anfragen nach Model, Client, Status |
| `nimproxy_ttft_seconds` | Zeit bis erstes Token kommt |
| `nimproxy_tokens_per_second` | Durchsatz |
| `nimproxy_upstream_seconds` | Upstream-Latenz gesamt |
| `nimproxy_queue_wait_seconds` | Wie lange Request in Queue wartete |
| `nimproxy_queue_depth` | Aktuell wartende Requests |
| `nimproxy_tpot_seconds` | Time per output token |
| `nimproxy_router_guard_blocked_total` | Durch GuardHook geblockt |
| `nimproxy_router_content_type_total` | Prompt-Typen (json/code/log/prose) |
| `nimproxy_router_task_profile_total` | Aufgabenprofile |
| `nimproxy_router_decisions_total` | Routing-Entscheidungen |
| `nimproxy_router_skill_hints_total` | Skill-Matching-Treffer |

---

## Datei → Feature Übersichtstabelle

| Datei | Feature | Schlüsselzeile(n) |
|---|---|---|
| `main.rs` | App starten | 4 (`nim_proxy::run()`) |
| `lib.rs` | AppState aufbauen | 676–697 |
| `lib.rs` | HTTP-Routen registrieren | 720–760 |
| `lib.rs` | Router aus Config bauen | 209–225 (`build_router`) |
| `config.rs` | RouterCfg-Parameter | 63–116 |
| `routes.rs` | Alle URL-Pfade | 7–50 |
| `routes.rs` | Route-Inventar-Test | 456–568 |
| `proxy.rs` | Request-Handler | Hauptfunktion |
| `proxy.rs` | Router-Workflow aufrufen | 522–543 |
| `proxy.rs` | 403 bei Guard-Block | 528–538 |
| `proxy.rs` | Label-Sanitisierung | 77–84 |
| `pool.rs` | Sliding-Window pro Key | `Lane` Struct |
| `pool.rs` | Deaktivierte Keys als State Carrier | 12–17 |
| `dispatch.rs` | FIFO-Queue | `run()` Zeile 69 |
| `dispatch.rs` | Stampede-Schutz | `GRANT_GAP` Zeile 26 |
| `governor.rs` | Worker-Fehler erkennen | `is_worker_exhausted` Zeile 43 |
| `governor.rs` | Adaptive Concurrency | `GROW_INTERVAL`, `DISSOLVE_AFTER` |
| `auth.rs` | Passwort-Hashing | `hash_password()` Zeile 73 |
| `auth.rs` | Session-Token-Aufbau | `SESSION_TTL_SECS` Zeile 30 |
| `auth.rs` | Timing-sicherer Vergleich | `ct_eq()` Zeile 35 |
| `settings.rs` | Config-Schreib-Pipeline | `commit()` Zeile 28–50 |
| `observation.rs` | Token-Zahlen lesen | `UsageObservations` Zeile 14 |
| `history.rs` | Metriken auf Disk | `SAMPLE_SECS` Zeile 22 |
| `presentation.rs` | HTML einbetten | `include_str!` Zeile 24–28 |
| `router.rs` | Virtueller Modell-Router | Vollständig in `vmr.md` |
| `router_workflow.rs` | GuardHook + Task-Analyse | Vollständig in `vmr.md` |
| `prober.rs` | Modell-Auto-Discovery | Hintergrund-Task |

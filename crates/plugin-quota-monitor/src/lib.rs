//! # plugin-quota-monitor
//!
//! LLM-Kontingent-Überwachung: TTL-Cache, Prometheus-Metriken, non-blocking.
//!
//! Konzept aus `vendor/anywhere-agents/` AA-09 —
//! kein Code übernommen, vollständige Neu-Implementierung.
//!
//! ## Kernkonzepte
//!
//! - **TTL-Cache:** Quota-Daten werden für eine konfigurierbare Dauer gecacht.
//! - **Prometheus-kompatibel:** Metriken können als Text-Exposition exportiert werden.
//! - **Non-blocking:** Quota-Abfragen blockieren nie den Haupt-Thread.
//! - **Schwellwert-Alarme:** konfigurierbare Warngrenzen (z.B. > 80% verbraucht).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use plugin_core::fehler::Ergebnis;
use plugin_core::typen::{
    Autoritaet, NimPlugin, PluginGesundheit, PluginId, PluginKontext, RolloutKanal,
};
use serde::{Deserialize, Serialize};

// ── QuotaWert ─────────────────────────────────────────────────────────────────

/// Gemessener Quota-Wert für ein Modell oder einen Provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaWert {
    /// Provider-Bezeichnung (z.B. `"nvidia-nim"`, `"openai"`).
    pub provider: String,
    /// Verbrauchte Einheiten.
    pub verbraucht: u64,
    /// Gesamtlimit. `None` wenn kein Limit bekannt.
    pub limit: Option<u64>,
    /// Einheit (z.B. `"tokens"`, `"requests"`).
    pub einheit: String,
}

impl QuotaWert {
    /// Berechnet den Verbrauchsprozentsatz (0–100). `None` wenn kein Limit.
    pub fn prozent(&self) -> Option<f64> {
        self.limit.map(|l| {
            if l == 0 {
                0.0
            } else {
                (self.verbraucht as f64 / l as f64 * 100.0).min(100.0)
            }
        })
    }

    /// Gibt `true` zurück wenn der Verbrauch über `schwellwert_prozent` liegt.
    pub fn ueber_schwellwert(&self, schwellwert_prozent: f64) -> bool {
        self.prozent().is_some_and(|p| p >= schwellwert_prozent)
    }
}

// ── CacheEintrag ──────────────────────────────────────────────────────────────

struct CacheEintrag {
    wert: QuotaWert,
    abgelaufen_nach: Instant,
}

impl CacheEintrag {
    fn neu(wert: QuotaWert, ttl: Duration) -> Self {
        Self {
            wert,
            abgelaufen_nach: Instant::now() + ttl,
        }
    }

    fn ist_abgelaufen(&self) -> bool {
        Instant::now() >= self.abgelaufen_nach
    }
}

// ── QuotaMonitor ──────────────────────────────────────────────────────────────

/// Interner Quota-Monitor mit TTL-Cache.
struct QuotaMonitor {
    cache: HashMap<String, CacheEintrag>,
    ttl: Duration,
    schwellwert_prozent: f64,
}

impl QuotaMonitor {
    fn neu(ttl: Duration, schwellwert_prozent: f64) -> Self {
        Self {
            cache: HashMap::new(),
            ttl,
            schwellwert_prozent,
        }
    }

    /// Setzt einen Quota-Wert im Cache.
    fn setzen(&mut self, key: String, wert: QuotaWert) {
        let ttl = self.ttl;
        self.cache.insert(key, CacheEintrag::neu(wert, ttl));
    }

    /// Liest aus dem Cache — gibt `None` zurück wenn nicht vorhanden oder abgelaufen.
    fn lesen(&self, key: &str) -> Option<&QuotaWert> {
        self.cache
            .get(key)
            .filter(|e| !e.ist_abgelaufen())
            .map(|e| &e.wert)
    }

    /// Bereinigt abgelaufene Einträge.
    fn bereinigen(&mut self) {
        self.cache.retain(|_, e| !e.ist_abgelaufen());
    }

    /// Alle aktiven (nicht abgelaufenen) Quota-Werte.
    fn alle_aktiven(&self) -> Vec<&QuotaWert> {
        self.cache
            .values()
            .filter(|e| !e.ist_abgelaufen())
            .map(|e| &e.wert)
            .collect()
    }

    /// Providers die über dem Schwellwert liegen.
    fn ueber_schwellwert(&self) -> Vec<&QuotaWert> {
        let sw = self.schwellwert_prozent;
        self.alle_aktiven()
            .into_iter()
            .filter(|q| q.ueber_schwellwert(sw))
            .collect()
    }

    /// Prometheus-kompatibles Text-Exposition-Format.
    fn als_prometheus_text(&self) -> String {
        let mut ausgabe = String::new();
        ausgabe.push_str("# HELP nimproxy_quota_verbraucht Verbrauchte Quota-Einheiten\n");
        ausgabe.push_str("# TYPE nimproxy_quota_verbraucht gauge\n");
        for eintrag in self.cache.values() {
            if eintrag.ist_abgelaufen() {
                continue;
            }
            let q = &eintrag.wert;
            ausgabe.push_str(&format!(
                r#"nimproxy_quota_verbraucht{{provider="{}", einheit="{}"}} {}"#,
                q.provider, q.einheit, q.verbraucht
            ));
            ausgabe.push('\n');
            if let Some(limit) = q.limit {
                ausgabe.push_str(&format!(
                    r#"nimproxy_quota_limit{{provider="{}", einheit="{}"}} {}"#,
                    q.provider, q.einheit, limit
                ));
                ausgabe.push('\n');
            }
        }
        ausgabe
    }
}

// ── QuotaMonitorPlugin ────────────────────────────────────────────────────────

/// Plugin für nicht-blockierende Quota-Überwachung.
pub struct QuotaMonitorPlugin {
    monitor: tokio::sync::Mutex<QuotaMonitor>,
}

impl QuotaMonitorPlugin {
    /// Erstellt das Plugin mit Standard-TTL (60 Sekunden) und 80%-Schwellwert.
    pub fn neu() -> Arc<Self> {
        Self::mit_konfiguration(Duration::from_secs(60), 80.0)
    }

    /// Erstellt das Plugin mit benutzerdefinierter Konfiguration.
    pub fn mit_konfiguration(ttl: Duration, schwellwert_prozent: f64) -> Arc<Self> {
        Arc::new(Self {
            monitor: tokio::sync::Mutex::new(QuotaMonitor::neu(ttl, schwellwert_prozent)),
        })
    }

    /// Setzt einen Quota-Wert.
    pub async fn setzen(&self, key: impl Into<String>, wert: QuotaWert) {
        self.monitor.lock().await.setzen(key.into(), wert);
    }

    /// Liest einen Quota-Wert aus dem Cache.
    pub async fn lesen(&self, key: &str) -> Option<QuotaWert> {
        self.monitor.lock().await.lesen(key).cloned()
    }

    /// Alle Providers die über dem Schwellwert liegen.
    pub async fn alarme(&self) -> Vec<QuotaWert> {
        self.monitor
            .lock()
            .await
            .ueber_schwellwert()
            .into_iter()
            .cloned()
            .collect()
    }

    /// Prometheus-Text-Exposition.
    pub async fn prometheus_text(&self) -> String {
        self.monitor.lock().await.als_prometheus_text()
    }

    /// Bereinigt abgelaufene Cache-Einträge.
    pub async fn bereinigen(&self) {
        self.monitor.lock().await.bereinigen();
    }
}

#[async_trait]
impl NimPlugin for QuotaMonitorPlugin {
    fn id(&self) -> PluginId {
        PluginId {
            name: "quota-monitor",
            version: "0.1.0",
            rollout: RolloutKanal::Stable,
        }
    }
    fn beschreibung(&self) -> &str {
        "LLM-Kontingent-Überwachung: TTL-Cache, Prometheus-Metriken, Schwellwert-Alarme."
    }
    fn autoritaet(&self) -> Autoritaet {
        Autoritaet::LokalLesend
    }
    async fn initialisieren(&self, _ctx: &PluginKontext) -> Ergebnis<()> {
        tracing::info!("QuotaMonitorPlugin initialisiert");
        Ok(())
    }
    async fn herunterfahren(&self) -> Ergebnis<()> {
        self.bereinigen().await;
        Ok(())
    }
    fn gesundheit(&self) -> PluginGesundheit {
        PluginGesundheit::Gesund
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_quota(provider: &str, verbraucht: u64, limit: Option<u64>) -> QuotaWert {
        QuotaWert {
            provider: provider.into(),
            verbraucht,
            limit,
            einheit: "tokens".into(),
        }
    }

    #[test]
    fn prozent_berechnung() {
        let q = test_quota("x", 80, Some(100));
        assert!((q.prozent().unwrap() - 80.0).abs() < 0.01);
    }

    #[test]
    fn prozent_ohne_limit() {
        let q = test_quota("x", 80, None);
        assert!(q.prozent().is_none());
    }

    #[test]
    fn ueber_schwellwert_erkannt() {
        let q = test_quota("x", 85, Some(100));
        assert!(q.ueber_schwellwert(80.0));
        assert!(!q.ueber_schwellwert(90.0));
    }

    #[test]
    fn cache_lesen_und_schreiben() {
        let mut monitor = QuotaMonitor::neu(Duration::from_secs(60), 80.0);
        monitor.setzen("k1".into(), test_quota("provider-a", 50, Some(100)));
        let gelesen = monitor.lesen("k1").unwrap();
        assert_eq!(gelesen.provider, "provider-a");
    }

    #[test]
    fn cache_abgelaufen_gibt_none() {
        let mut monitor = QuotaMonitor::neu(Duration::from_millis(1), 80.0);
        monitor.setzen("k1".into(), test_quota("x", 10, Some(100)));
        std::thread::sleep(Duration::from_millis(5));
        assert!(monitor.lesen("k1").is_none());
    }

    #[test]
    fn alarm_bei_hohem_verbrauch() {
        let mut monitor = QuotaMonitor::neu(Duration::from_secs(60), 80.0);
        monitor.setzen("k1".into(), test_quota("high", 90, Some(100)));
        monitor.setzen("k2".into(), test_quota("low", 10, Some(100)));
        let alarme = monitor.ueber_schwellwert();
        assert_eq!(alarme.len(), 1);
        assert_eq!(alarme[0].provider, "high");
    }

    #[test]
    fn prometheus_text_format() {
        let mut monitor = QuotaMonitor::neu(Duration::from_secs(60), 80.0);
        monitor.setzen("k1".into(), test_quota("test-prov", 42, Some(100)));
        let text = monitor.als_prometheus_text();
        assert!(text.contains("nimproxy_quota_verbraucht"));
        assert!(text.contains("test-prov"));
        assert!(text.contains("42"));
    }

    #[test]
    fn bereinigen_entfernt_abgelaufene() {
        let mut monitor = QuotaMonitor::neu(Duration::from_millis(1), 80.0);
        monitor.setzen("k1".into(), test_quota("x", 1, None));
        std::thread::sleep(Duration::from_millis(5));
        monitor.bereinigen();
        assert!(monitor.cache.is_empty());
    }
}

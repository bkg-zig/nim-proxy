# vendor-repo.md

Projekt: `/workspace/projects/nim-proxy`
Vendor-Pfad (original): `/workspace/projects/nim-proxy/vendor`
Erfasst: 2026-10-17 16:53 UTC  ·  Groesse: 0.7 GB

Der Ordner `vendor/` enthielt eigene Klone fremder Projekte (keine Paket-Abhaengigkeiten).
Wiederherstellung: Archiv aus dem Bucket laden und entpacken oder Repos neu klonen.

## Git-Repositories (8)

| Relativer Pfad | Origin-URL | Branch | Commit | Upstream | geaenderte Dateien | lokale Branches |
|---|---|---|---|---|---|---|
| `AIForge` | https://github.com/sheep-programmer/AIForge/ | main | `9ff5af443daa1a7ff036a1acb8542563f632a47f` | origin/main | 0 | 1 |
| `AgentRepoRouter` | https://github.com/wufei-png/AgentRepoRouter | main | `9330684324c6cb0f684ecdecb95e9d7c2877eaa8` | origin/main | 0 | 1 |
| `Wax` | https://github.com/christopherkarani/Wax | main | `f8c42aab702a934031a3c0aaa67886090dad672b` | origin/main | 0 | 1 |
| `Workflow-skill-router` | https://github.com/eric861129/Workflow-skill-router | main | `920db31dbc9c801704bfcf0c00448bfbeeb9d511` | origin/main | 0 | 1 |
| `anywhere-agents` | https://github.com/yzhao062/anywhere-agents | main | `0ba8e6f7a2240a47cbe7ace1b1dbca794fa161f5` | origin/main | 0 | 1 |
| `headroom` | https://github.com/headroomlabs-ai/headroom | main | `66f426171bab32692cf93d2b656a8e4be9004186` | origin/main | 0 | 1 |
| `prompt-enhancer-cli` | https://github.com/involvex/prompt-enhancer-cli | main | `045fc40ee5f20f77a15009dc9e8a9cb0f4527f23` | origin/main | 0 | 1 |
| `skilldb` | https://github.com/AmazingAng/skilldb | main | `f6ebcf69931d9e51d964e3a5b8559cb042437327` | origin/main | 0 | 1 |

## Lose Dateien (2)

| Datei | Groesse |
|---|---|
| `features.md` | 0.03 MB |
| `vmr.md` | 0.02 MB |

## Archiv-Sicherung

- Bucket-Objekt: `vendor/workspace__projects__nim-proxy/vendor.tar.zst` (Bucket `eysho-it/dump`)
- Groesse: 0.56 GB
- sha256: `22ff71ab360df42cf011f24064122dae3344f7edc9c2f9d47e6f792691a0fa4e`
- Verifikation: Rueck-Download + sha256-Vergleich + `zstd -t` bestanden (2026-10-17 16:53)

```bash
hf buckets cp hf://buckets/eysho-it/dump/vendor/workspace__projects__nim-proxy/vendor.tar.zst /tmp/vendor.tar.zst
zstd -t /tmp/vendor.tar.zst
tar -C /workspace/projects/nim-proxy -xf /tmp/vendor.tar.zst
```

# Which versions go together

axidps writes `.axlog` files with axilog built in; AxiBridge reads them with the
`@axiapps/axilog` npm package. Each pins axilog on its own, so this page shows what
each release was built with.

Two numbers matter:

- **.axlog container** (`axlog-format`'s `VERSION`, major.minor). A reader opens any file
  with the same major. A different major means AxiBridge can't open the file at all.
- **Stored results** (`RESULTS_VERSION`). axidps stores parse results in each `.axlog`.
  AxiBridge uses them only when its axilog has the same number (and the same
  `STORED_DEFAULT_OPTS`); otherwise it analyzes the fight again. Still correct, just slower.

So for the fast path, axidps's axilog pin should have the same stored-results number as
AxiBridge's. `scripts/axi-compat.mjs` checks this in all three repos' CI (axidps fails on
drift, AxiBridge and axilog warn), and regenerates the tables below:

```
GITHUB_TOKEN=... node scripts/axi-compat.mjs --history 8 --write-doc docs/COMPATIBILITY.md
```

Run it after any axilog, axidps or AxiBridge release that changes a pin.

<!-- axi-compat:begin -->
## Current pins

| | axilog | .axlog container | stored results |
|---|---|---|---|
| axidps writes with | 1.23.0 (`ff28ba5`) | 1.3 | v2 |
| AxiBridge reads with | 1.26.0 | 1.3 | v5 |
| axilog main | 1.26.0 | | |

- **DRIFT** (stored results): axidps stores results v2 (axilog 1.23.0), AxiBridge expects v5 (axilog 1.26.0): AxiBridge re-analyzes every fight instead of using them. Move axidps's axilog pin to v1.26.0.

## Last 8 releases

### axidps releases

| axidps | axilog | .axlog container | stored results |
|---|---|---|---|
| v1.2.4 | 1.23.0 | 1.3 | v2 |
| v1.2.3 | 1.23.0 | 1.3 | v2 |
| v1.2.2 | 1.23.0 | 1.3 | v2 |
| v1.2.1 | 1.23.0 | 1.3 | v2 |
| v1.2.0 | 1.23.0 | 1.3 | v2 |
| v1.1.7 | 1.18.0 | – | – |
| v1.1.6 | 1.18.0 | – | – |
| v1.1.5 | 1.18.0 | – | – |

### AxiBridge releases

| AxiBridge | axilog | .axlog container | stored results |
|---|---|---|---|
| v3.33.0 | 1.26.0 | 1.3 | v5 |
| v3.32.0 | 1.25.0 | 1.3 | v4 |
| v3.31.0 | 1.24.0 | 1.3 | v3 |
| v3.30.0 | 1.24.0 | 1.3 | v3 |
| v3.29.0 | 1.24.0 | 1.3 | v3 |
| v3.28.0 | 1.22.0 | 1.2 | v2 |
| v3.27.0 | 1.21.0 | 1.2 | v1 |
| v3.26.0 | 1.20.0 | 1.1 | v1 |

### axilog releases

| axilog | .axlog container | stored results |
|---|---|---|
| v1.26.0 | 1.3 | v5 |
| v1.25.0 | 1.3 | v4 |
| v1.24.0 | 1.3 | v3 |
| v1.23.0 | 1.3 | v2 |
| v1.22.0 | 1.2 | v2 |
| v1.21.0 | 1.2 | v1 |
| v1.20.0 | 1.1 | v1 |
| v1.19.0 | 1.0 | – |
<!-- axi-compat:end -->

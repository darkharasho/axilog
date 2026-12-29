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
| axidps writes with | 1.29.0 (`5d1ff56`) | 1.3 | v9 |
| AxiBridge reads with | 1.29.0 | 1.3 | v9 |
| axilog main | 1.29.0 | | |

All checks pass: AxiBridge can open the `.axlog` files axidps writes and uses their stored results.

## Last 8 releases

### axidps releases

| axidps | axilog | .axlog container | stored results |
|---|---|---|---|
| v1.7.20 | 1.29.0 | 1.3 | v9 |
| v1.7.19 | 1.28.0 | 1.3 | v8 |
| v1.7.18 | 1.28.0 | 1.3 | v8 |
| v1.7.17 | 1.28.0 | 1.3 | v8 |
| v1.7.16 | 1.28.0 | 1.3 | v8 |
| v1.7.15 | 1.28.0 | 1.3 | v8 |
| v1.7.14 | 1.28.0 | 1.3 | v8 |
| v1.7.13 | 1.28.0 | 1.3 | v8 |

### AxiBridge releases

| AxiBridge | axilog | .axlog container | stored results |
|---|---|---|---|
| v3.37.1 | 1.29.0 | 1.3 | v9 |
| v3.37.0 | 1.28.0 | 1.3 | v8 |
| v3.36.0 | 1.27.0 | 1.3 | v7 |
| v3.35.0 | 1.26.0 | 1.3 | v5 |
| v3.34.0 | 1.26.0 | 1.3 | v5 |
| v3.33.0 | 1.26.0 | 1.3 | v5 |
| v3.32.0 | 1.25.0 | 1.3 | v4 |
| v3.31.0 | 1.24.0 | 1.3 | v3 |

### axilog releases

| axilog | .axlog container | stored results |
|---|---|---|
| v1.29.0 | 1.3 | v9 |
| v1.28.0 | 1.3 | v8 |
| v1.27.0 | 1.3 | v7 |
| v1.26.0 | 1.3 | v5 |
| v1.25.0 | 1.3 | v4 |
| v1.24.0 | 1.3 | v3 |
| v1.23.0 | 1.3 | v2 |
| v1.22.0 | 1.2 | v2 |
<!-- axi-compat:end -->

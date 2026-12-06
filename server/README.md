# Vanta API

FastAPI service for profiles, skins, presence and client builds.

## Run

```sh
cp .env.example .env
# fill VANTA_SECRET (>= 32 chars) and VANTA_ADMIN_TOKEN
docker compose up -d --build
curl http://127.0.0.1:8787/health
```

The API binds to `127.0.0.1:8787`. Public HTTPS is handled by the optional
Caddy service:

```sh
VANTA_HOST=api.getvanta.xyz docker compose --profile tls up -d
```

The hostname must point at this machine with the Cloudflare proxy disabled so
the TLS-ALPN challenge can complete on port 443. Port 80 is not used.

Data is kept in the `vanta_data` volume. Back it up with:

```sh
docker run --rm -v vanta_data:/data -v "$PWD:/out" alpine \
  tar czf /out/vanta-data.tar.gz -C /data .
```

## Tests

```sh
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt pytest
.venv/bin/python -m pytest -q
```

## Environment

| Variable | Default | Notes |
| --- | --- | --- |
| `VANTA_SECRET` | required | HMAC key for bearer tokens, ≥ 32 characters |
| `VANTA_ADMIN_TOKEN` | empty | Required to publish mod builds |
| `VANTA_PUBLIC_URL` | `https://api.getvanta.xyz` | Fallback for absolute URLs |
| `VANTA_DATA_DIR` | `/app/data` | Database, skins and mods |
| `VANTA_MAX_SKIN_BYTES` | `524288` | Upload limit |
| `VANTA_TOKEN_TTL_DAYS` | `30` | Token lifetime |
| `VANTA_RATE_LIMIT` | `240` | Writes per minute per IP; reads get 5× |
| `VANTA_LOG_LEVEL` | `info` | Standard logging level |

Absolute URLs are built from the request host (`X-Forwarded-*` is trusted from
the Compose network), so the same container works behind any hostname.

# Reverse-proxy baseline

Keep the Compose publication on `127.0.0.1`. The reverse proxy should run on the same host,
terminate TLS, and be the only process listening on the external interface.

The current spike lacks end-user authentication and must remain private (for example behind a
VPN and an additional proxy authentication layer). These examples do not make the application
production-ready.

## NGINX example

```nginx
server {
    listen 443 ssl http2;
    server_name panel.example.com;

    ssl_certificate     /etc/letsencrypt/live/panel.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/panel.example.com/privkey.pem;

    client_max_body_size 2m;
    proxy_connect_timeout 5s;
    proxy_read_timeout 60s;
    proxy_send_timeout 60s;

    location ^~ /internal/ {
        return 404;
    }

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto https;
        proxy_set_header X-Request-ID $request_id;
    }
}
```

Add an HTTP-to-HTTPS redirect, certificate renewal, access restrictions, and rate limiting in
the host’s managed NGINX configuration. Do not proxy `/internal/`; the worker reaches that path
over the Compose control network.

## Caddy example

```caddyfile
panel.example.com {
    encode zstd gzip
    request_body {
        max_size 2MB
    }
    @internal path /internal/*
    respond @internal 404
    reverse_proxy 127.0.0.1:8080
}
```

## Verification

```bash
curl --fail --resolve panel.example.com:443:127.0.0.1 \
  https://panel.example.com/api/v1/system/health
```

Verify that port 8080 is not reachable from another host and that `/internal/` is denied at the
proxy boundary. The current API does not document trusted-proxy processing, so forwarded client
addresses must not be treated as an application security control.

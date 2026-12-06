package xyz.vanta.client;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.net.URI;
import java.net.URLEncoder;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;

public final class VantaApi {
    private final VantaConfig config;
    private final HttpClient http = HttpClient.newBuilder()
            .connectTimeout(Duration.ofSeconds(8))
            .followRedirects(HttpClient.Redirect.NORMAL)
            .build();

    public VantaApi(VantaConfig config) {
        this.config = config;
    }

    public CompletableFuture<JsonObject> clients(List<UUID> uuids) {
        StringBuilder query = new StringBuilder();
        for (UUID uuid : uuids) {
            if (!query.isEmpty()) {
                query.append(',');
            }
            query.append(uuid.toString().replace("-", ""));
        }
        HttpRequest request = HttpRequest.newBuilder(uri("/api/v1/clients?uuids=" + URLEncoder.encode(query.toString(), StandardCharsets.UTF_8)))
                .timeout(Duration.ofSeconds(10))
                .header("Accept", "application/json")
                .GET()
                .build();
        return send(request);
    }

    public CompletableFuture<JsonObject> heartbeat(UUID uuid, String name) {
        JsonObject body = new JsonObject();
        body.addProperty("uuid", uuid.toString().replace("-", ""));
        body.addProperty("username", name);
        body.addProperty("client_version", VantaRuntime.VERSION);
        body.addProperty("mc_version", VantaRuntime.MINECRAFT);
        body.addProperty("loader", "fabric");
        HttpRequest request = HttpRequest.newBuilder(uri("/api/v1/clients/heartbeat"))
                .timeout(Duration.ofSeconds(10))
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body.toString()))
                .build();
        return send(request);
    }

    /**
     * Fetch a player's skin. The caller inspects the status: 200 carries new
     * bytes, 304 means the cached digest is still current and 404 means the
     * player has no uploaded skin.
     */
    public CompletableFuture<HttpResponse<byte[]>> skin(UUID uuid, String digest) {
        HttpRequest.Builder builder = HttpRequest.newBuilder(uri("/api/v1/skins/" + uuid.toString().replace("-", "")))
                .timeout(Duration.ofSeconds(15))
                .header("Accept", "image/png")
                .GET();
        if (digest != null && !digest.isEmpty()) {
            builder.header("If-None-Match", "\"" + digest + "\"");
        }
        return http.sendAsync(builder.build(), HttpResponse.BodyHandlers.ofByteArray());
    }

    private CompletableFuture<JsonObject> send(HttpRequest request) {
        return http.sendAsync(request, HttpResponse.BodyHandlers.ofString()).thenApply(response -> {
            if (response.statusCode() < 200 || response.statusCode() >= 300) {
                throw new IllegalStateException("request failed: " + response.statusCode());
            }
            return JsonParser.parseString(response.body()).getAsJsonObject();
        });
    }

    private URI uri(String path) {
        return URI.create(config.apiUrl + path);
    }
}

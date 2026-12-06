package xyz.vanta.client;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonSyntaxException;
import net.fabricmc.loader.api.FabricLoader;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;

public final class VantaConfig {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

    public boolean enabled = true;
    public String apiUrl = "https://api.getvanta.xyz";
    public boolean badges = true;
    public boolean ping = true;
    public boolean skins = true;
    public boolean header = true;
    public int refreshSeconds = 60;

    public static Path directory() {
        return FabricLoader.getInstance().getConfigDir().resolve("vanta");
    }

    public static VantaConfig load() {
        Path path = directory().resolve("config.json");
        if (Files.isRegularFile(path)) {
            try {
                VantaConfig config = GSON.fromJson(Files.readString(path, StandardCharsets.UTF_8), VantaConfig.class);
                if (config != null) {
                    return config.sanitized();
                }
            } catch (IOException | JsonSyntaxException error) {
                // Keep the unreadable file instead of replacing it with defaults,
                // so a hand-edited config can be repaired after a typo.
                System.err.println("[Vanta] ignoring invalid config: " + error.getMessage());
                return new VantaConfig();
            }
        }
        VantaConfig config = new VantaConfig();
        config.save();
        return config;
    }

    private VantaConfig sanitized() {
        if (apiUrl == null || apiUrl.isBlank()) {
            apiUrl = "https://api.getvanta.xyz";
        }
        while (apiUrl.endsWith("/")) {
            apiUrl = apiUrl.substring(0, apiUrl.length() - 1);
        }
        refreshSeconds = Math.max(30, Math.min(refreshSeconds, 900));
        return this;
    }

    public void save() {
        try {
            Path path = directory().resolve("config.json");
            Files.createDirectories(path.getParent());
            Files.writeString(path, GSON.toJson(this), StandardCharsets.UTF_8);
        } catch (IOException ignored) {
        }
    }
}

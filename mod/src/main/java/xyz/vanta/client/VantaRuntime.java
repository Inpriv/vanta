package xyz.vanta.client;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public final class VantaRuntime {
    public static final String VERSION = "0.2.0";
    public static final String MINECRAFT = "26.3";
    private static final int TICKS_PER_SECOND = 20;

    private static final Map<UUID, Long> VANTA_PLAYERS = new ConcurrentHashMap<>();
    private static final Map<UUID, String> MODELS = new ConcurrentHashMap<>();

    private static VantaConfig config;
    private static VantaApi api;
    private static VantaSkins skins;
    private static ClientLevel lastLevel;
    private static UUID lastPlayer;
    private static long ticks;
    private static long lastRefresh;
    private static boolean initialized;

    private VantaRuntime() {
    }

    public static void init() {
        config = VantaConfig.load();
        api = new VantaApi(config);
        skins = new VantaSkins(config, api);
        initialized = true;
        if (config.enabled) {
            System.out.println("[Vanta] client cosmetics enabled for Minecraft " + MINECRAFT);
        }
    }

    public static boolean enabled() {
        return initialized && config != null && config.enabled;
    }

    public static VantaConfig config() {
        return config;
    }

    public static VantaSkins skins() {
        return skins;
    }

    public static boolean isVanta(UUID uuid) {
        if (!enabled()) {
            return false;
        }
        Minecraft minecraft = Minecraft.getInstance();
        if (minecraft.player != null && minecraft.player.getUUID().equals(uuid)) {
            return true;
        }
        Long stamp = VANTA_PLAYERS.get(uuid);
        return stamp != null && System.currentTimeMillis() - stamp < 10 * 60 * 1000L;
    }

    public static String model(UUID uuid) {
        return MODELS.getOrDefault(uuid, "classic");
    }

    public static void tick() {
        if (!enabled()) {
            return;
        }
        Minecraft minecraft = Minecraft.getInstance();
        ticks++;
        if (minecraft.level != lastLevel) {
            lastLevel = minecraft.level;
            // Presence is scoped to the current server; a badge must not survive
            // a reconnect to a server where the player is not running Vanta.
            VANTA_PLAYERS.clear();
            MODELS.clear();
            if (lastLevel != null) {
                lastRefresh = 0L;
                if (config.header) {
                    applyHeader(minecraft);
                }
            }
        }
        UUID self = minecraft.player == null ? null : minecraft.player.getUUID();
        if (self != null && !self.equals(lastPlayer)) {
            lastPlayer = self;
            skins().applyLocal(self);
        }
        if (self != null && ticks % 100 == 0) {
            skins().checkLocal(self);
        }
        if (minecraft.player != null && ticks % (config.refreshSeconds * TICKS_PER_SECOND) == 0
                && System.currentTimeMillis() - lastRefresh > config.refreshSeconds * 1000L) {
            refresh(minecraft);
        }
    }

    private static void applyHeader(Minecraft minecraft) {
        var tab = minecraft.gui.hud.getTabList();
        var accessor = (xyz.vanta.client.mixin.PlayerTabOverlayAccessor) tab;
        // The mixin normalises every server header. Only seed a default when
        // the server has not sent one yet; passing an existing header back in
        // would brand it twice.
        if (config.header && accessor.vanta$header() == null) {
            tab.setHeader(null);
        }
    }

    private static void refresh(Minecraft minecraft) {
        lastRefresh = System.currentTimeMillis();
        if (minecraft.player == null) {
            return;
        }
        UUID self = minecraft.player.getUUID();
        String name = minecraft.player.getGameProfile().name();
        api.heartbeat(self, name).whenComplete((json, error) -> {
            if (error == null) {
                VANTA_PLAYERS.put(self, System.currentTimeMillis());
            }
        });
        skins().refresh(self, model(self));

        ClientPacketListener connection = minecraft.getConnection();
        if (connection == null) {
            return;
        }
        List<UUID> uuids = new ArrayList<>();
        Set<UUID> seen = new HashSet<>();
        for (PlayerInfo info : connection.getOnlinePlayers()) {
            UUID uuid = info.getProfile().id();
            if (uuid != null && seen.add(uuid)) {
                uuids.add(uuid);
            }
        }
        if (uuids.isEmpty()) {
            return;
        }
        if (uuids.size() > 100) {
            uuids = uuids.subList(0, 100);
        }
        api.clients(uuids).whenComplete((json, error) -> {
            if (error != null || json == null) {
                return;
            }
            JsonArray clients = json.getAsJsonArray("clients");
            if (clients == null) {
                return;
            }
            long now = System.currentTimeMillis();
            for (JsonElement element : clients) {
                if (!element.isJsonObject()) {
                    continue;
                }
                JsonObject client = element.getAsJsonObject();
                try {
                    UUID uuid = uuid(client.get("uuid").getAsString());
                    VANTA_PLAYERS.put(uuid, now);
                    String model = client.has("model") && !client.get("model").isJsonNull()
                            ? client.get("model").getAsString()
                            : "classic";
                    MODELS.put(uuid, model);
                    if (config.skins) {
                        skins().refresh(uuid, model);
                    }
                } catch (RuntimeException ignored) {
                }
            }
        });
    }

    private static UUID uuid(String raw) {
        String value = raw.replace("-", "");
        long most = Long.parseUnsignedLong(value.substring(0, 16), 16);
        long least = Long.parseUnsignedLong(value.substring(16), 16);
        return new UUID(most, least);
    }
}

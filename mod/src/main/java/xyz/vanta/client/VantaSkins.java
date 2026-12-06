package xyz.vanta.client;

import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.core.ClientAsset;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.player.PlayerModelType;
import net.minecraft.world.entity.player.PlayerSkin;
import com.mojang.blaze3d.platform.NativeImage;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.HexFormat;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public final class VantaSkins {
    private static final long RETRY_MS = 5 * 60 * 1000L;

    private final VantaConfig config;
    private final VantaApi api;
    private final Map<UUID, PlayerSkin> skins = new ConcurrentHashMap<>();
    private final Map<UUID, String> hashes = new ConcurrentHashMap<>();
    private final Map<UUID, Long> attempts = new ConcurrentHashMap<>();
    private final Map<UUID, Long> missing = new ConcurrentHashMap<>();
    private long localStamp = -1L;

    public VantaSkins(VantaConfig config, VantaApi api) {
        this.config = config;
        this.api = api;
    }

    public PlayerSkin forPlayer(UUID uuid) {
        if (!config.skins) {
            return null;
        }
        return skins.get(uuid);
    }

    public void refresh(UUID uuid, String model) {
        if (!config.skins || uuid == null) {
            return;
        }
        long now = System.currentTimeMillis();
        Long missingAt = missing.get(uuid);
        if (missingAt != null && now - missingAt < RETRY_MS) {
            return;
        }
        Long attempted = attempts.get(uuid);
        if (attempted != null && now - attempted < RETRY_MS) {
            return;
        }
        attempts.put(uuid, now);
        api.skin(uuid, hashes.get(uuid)).whenComplete((response, error) -> {
            if (error != null) {
                return;
            }
            int status = response.statusCode();
            if (status == 304) {
                return;
            }
            if (status == 404) {
                missing.put(uuid, System.currentTimeMillis());
                return;
            }
            byte[] bytes = response.body();
            if (status != 200 || bytes == null || bytes.length == 0) {
                return;
            }
            String digest = sha256(bytes);
            if (digest.equals(hashes.get(uuid))) {
                return;
            }
            missing.remove(uuid);
            Minecraft.getInstance().execute(() -> install(uuid, bytes, model, digest));
        });
    }

    /** Apply config/vanta/local-skin.png for the local player, without the API. */
    public void applyLocal(UUID self) {
        if (!config.skins) {
            return;
        }
        Path local = VantaConfig.directory().resolve("local-skin.png");
        if (!Files.isRegularFile(local)) {
            return;
        }
        try {
            long stamp = Files.getLastModifiedTime(local).toMillis();
            byte[] bytes = Files.readAllBytes(local);
            localStamp = stamp;
            String model = readModel();
            Minecraft.getInstance().execute(() -> {
                String digest = sha256(bytes);
                if (!digest.equals(hashes.get(self))) {
                    install(self, bytes, model, digest);
                }
            });
        } catch (IOException ignored) {
        }
    }

    public void checkLocal(UUID self) {
        Path local = VantaConfig.directory().resolve("local-skin.png");
        if (!Files.isRegularFile(local)) {
            return;
        }
        try {
            long stamp = Files.getLastModifiedTime(local).toMillis();
            if (stamp != localStamp) {
                applyLocal(self);
            }
        } catch (IOException ignored) {
        }
    }

    private String readModel() {
        Path model = VantaConfig.directory().resolve("local-skin.model");
        try {
            if (Files.isRegularFile(model)) {
                return Files.readString(model).trim();
            }
        } catch (IOException ignored) {
        }
        return "classic";
    }

    private void install(UUID uuid, byte[] bytes, String model, String digest) {
        NativeImage image;
        try {
            image = NativeImage.read(bytes);
        } catch (IOException error) {
            return;
        }
        int width = image.getWidth();
        int height = image.getHeight();
        if (width != 64 || (height != 64 && height != 32)) {
            image.close();
            return;
        }
        String path = uuid.toString().replace("-", "");
        Identifier id = Identifier.fromNamespaceAndPath("vanta", "skins/" + path);
        Identifier texture = Identifier.fromNamespaceAndPath("vanta", "textures/skins/" + path + ".png");
        Minecraft.getInstance().getTextureManager().register(texture, new DynamicTexture(() -> "vanta-skin-" + path, image));
        PlayerModelType type = "slim".equals(model) ? PlayerModelType.SLIM : PlayerModelType.WIDE;
        PlayerSkin skin = PlayerSkin.insecure(new ClientAsset.ResourceTexture(id, texture), null, null, type);
        skins.put(uuid, skin);
        hashes.put(uuid, digest);
    }

    private static String sha256(byte[] data) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(data));
        } catch (Exception error) {
            return "";
        }
    }
}

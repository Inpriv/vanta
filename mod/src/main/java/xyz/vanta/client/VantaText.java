package xyz.vanta.client;

import net.minecraft.ChatFormatting;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

import java.util.Optional;
import java.util.UUID;

public final class VantaText {
    private static final int WHITE = 0xFFFFFF;
    private static final char LOGO_CHAR = '\ue000';
    private static final Identifier LOGO_FONT = Identifier.fromNamespaceAndPath("vanta", "logo");
    private static final Style LOGO = Style.EMPTY.withFont(new FontDescription.Resource(LOGO_FONT)).withColor(WHITE);

    private VantaText() {
    }

    public static MutableComponent logo() {
        return Component.literal(String.valueOf(LOGO_CHAR)).withStyle(LOGO);
    }

    public static Component header(Component server) {
        if (server == null || server.getString().isBlank()) {
            return brandLine();
        }
        String plain = server.getString();
        // Servers send the mark as a bare private-use character. Rendering that
        // directly falls back to Unifont's placeholder (which looks like "0"),
        // so rebuild the server text with the styled Vanta glyph instead of
        // prepending a second, duplicated line.
        if (plain.indexOf(LOGO_CHAR) >= 0) {
            return rebrand(server);
        }
        if (plain.stripLeading().regionMatches(true, 0, "VANTA", 0, "VANTA".length())) {
            return Component.empty()
                    .append(logo())
                    .append(Component.literal(" "))
                    .append(rebrand(server));
        }
        return Component.empty()
                .append(brandLine())
                .append(Component.literal("\n"))
                .append(rebrand(server));
    }

    private static MutableComponent brandLine() {
        return Component.empty()
                .append(logo())
                .append(Component.literal(" VANTA").withStyle(Style.EMPTY.withColor(WHITE).withBold(true)));
    }

    /**
     * Copies a component while replacing every bare {@code U+E000} with the
     * Vanta bitmap glyph. The server can therefore brand player names and the
     * tab header without shipping a font; the client only adds the style.
     */
    public static Component rebrand(Component source) {
        if (source == null) {
            return null;
        }
        MutableComponent out = Component.empty();
        source.visit((style, text) -> {
            appendStyled(out, style, text);
            return Optional.empty();
        }, Style.EMPTY);
        return out;
    }

    private static void appendStyled(MutableComponent out, Style style, String text) {
        int start = 0;
        int index;
        while ((index = text.indexOf(LOGO_CHAR, start)) >= 0) {
            if (index > start) {
                out.append(Component.literal(text.substring(start, index)).withStyle(style));
            }
            out.append(logo());
            start = index + 1;
        }
        if (start < text.length()) {
            out.append(Component.literal(text.substring(start)).withStyle(style));
        }
    }

    public static Component decorate(PlayerInfo info, Component base) {
        VantaConfig config = VantaRuntime.config();
        if (config == null || base == null) {
            return null;
        }
        UUID uuid = info.getProfile().id();
        boolean vanta = VantaRuntime.isVanta(uuid);
        if (!vanta && !config.ping) {
            return null;
        }
        // A server that already sends the mark owns the badge; normalise it
        // instead of appending a second one.
        boolean serverBadge = base.getString().indexOf(LOGO_CHAR) >= 0;
        MutableComponent out = Component.empty().append(rebrand(base));
        if (vanta && config.badges && !serverBadge) {
            out.append(Component.literal(" "));
            out.append(logo());
        }
        if (config.ping) {
            out.append(Component.literal(" " + Math.max(0, info.getLatency()) + "ms").withStyle(ChatFormatting.GRAY));
        }
        return out;
    }
}

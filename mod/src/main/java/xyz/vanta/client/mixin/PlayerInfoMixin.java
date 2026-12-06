package xyz.vanta.client.mixin;

import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.world.entity.player.PlayerSkin;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import xyz.vanta.client.VantaRuntime;

import java.util.UUID;

@Mixin(PlayerInfo.class)
public abstract class PlayerInfoMixin {
    @Inject(method = "getSkin", at = @At("RETURN"), cancellable = true)
    private void vanta$getSkin(CallbackInfoReturnable<PlayerSkin> cir) {
        if (!VantaRuntime.enabled()) {
            return;
        }
        UUID uuid = ((PlayerInfo) (Object) this).getProfile().id();
        PlayerSkin skin = VantaRuntime.skins().forPlayer(uuid);
        if (skin != null) {
            cir.setReturnValue(skin);
        }
    }
}

package xyz.vanta.client.mixin;

import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.player.PlayerSkin;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import xyz.vanta.client.VantaRuntime;

import java.util.UUID;

@Mixin(AbstractClientPlayer.class)
public abstract class AbstractClientPlayerMixin {
    @Inject(method = "getSkin", at = @At("RETURN"), cancellable = true)
    private void vanta$getSkin(CallbackInfoReturnable<PlayerSkin> cir) {
        if (!VantaRuntime.enabled()) {
            return;
        }
        UUID uuid = ((Player) (Object) this).getUUID();
        PlayerSkin skin = VantaRuntime.skins().forPlayer(uuid);
        if (skin != null) {
            cir.setReturnValue(skin);
        }
    }
}

package xyz.vanta.client.mixin;

import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;
import xyz.vanta.client.VantaRuntime;
import xyz.vanta.client.VantaText;

@Mixin(PlayerTabOverlay.class)
public abstract class PlayerTabOverlayMixin {
    @Shadow
    private Component header;

    @Inject(method = "getNameForDisplay", at = @At("RETURN"), cancellable = true)
    private void vanta$decorateName(PlayerInfo info, CallbackInfoReturnable<Component> cir) {
        if (!VantaRuntime.enabled()) {
            return;
        }
        Component decorated = VantaText.decorate(info, cir.getReturnValue());
        if (decorated != null) {
            cir.setReturnValue(decorated);
        }
    }

    @Inject(method = "setHeader", at = @At("HEAD"), cancellable = true)
    private void vanta$setHeader(Component value, CallbackInfo ci) {
        if (!VantaRuntime.enabled() || !VantaRuntime.config().header) {
            return;
        }
        this.header = VantaText.header(value);
        ci.cancel();
    }
}

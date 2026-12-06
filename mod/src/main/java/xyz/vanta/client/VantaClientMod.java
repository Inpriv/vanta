package xyz.vanta.client;

import net.fabricmc.api.ClientModInitializer;

public final class VantaClientMod implements ClientModInitializer {
    @Override
    public void onInitializeClient() {
        VantaRuntime.init();
    }
}

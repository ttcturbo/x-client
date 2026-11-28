package com.tungsahur;

import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.CycleButton;
import net.minecraft.client.gui.components.StringWidget;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/** Settings screen, from Mod Menu's Configure button. Widgets only, so it works on every version. */
public final class ConfigScreen extends Screen {
   private final Screen parent;

   public ConfigScreen(Screen parent) {
      super(Component.literal("Tung Tung Sahur"));
      this.parent = parent;
   }

   @Override
   protected void init() {
      Config c = Config.get();
      int w = 260;
      int x = this.width / 2 - w / 2;
      int y = Math.max(20, this.height / 2 - 112);
      this.addRenderableWidget(new StringWidget(x, y, w, 12, Component.literal("Tung Tung Sahur"), this.font));
      y += 22;

      this.addRenderableWidget(CycleButton.onOffBuilder(c.killEffect)
         .create(x, y, w, 20, Component.literal("Kill effect"), (b, v) -> {
            c.killEffect = v;
            Config.save();
         }));
      y += 24;
      this.addRenderableWidget(CycleButton.<Boolean>builder(v -> Component.literal(v ? "Players and mobs" : "Players only"), c.killEffectMobs)
         .withValues(Boolean.FALSE, Boolean.TRUE)
         .create(x, y, w, 20, Component.literal("Kill effect plays on"), (b, v) -> {
            c.killEffectMobs = v;
            Config.save();
         }));
      y += 32;
      this.addRenderableWidget(Button.builder(Component.literal("Done"), b -> this.onClose()).bounds(x + w / 2 - 50, y, 100, 20).build());
   }

   @Override
   public void onClose() {
      Config.save();
      CompatClient.setScreen(this.parent);
   }
}

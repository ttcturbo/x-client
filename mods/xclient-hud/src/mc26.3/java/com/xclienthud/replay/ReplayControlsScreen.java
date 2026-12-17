package com.xclienthud.replay;

import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.ChatKeySounds;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** The playback bar with the mouse free to use it. Esc, or a click anywhere else, goes back to looking around. */
final class ReplayControlsScreen extends Screen {
   private static final String KEYS = "P pause    Left/Right skip    Up/Down speed    C view    N next player    H hide bar";
   private final List<ReplayUi.Hit> hits = new ArrayList<>();
   private int drag = -1;

   ReplayControlsScreen() {
      super(Component.literal("Replay"));
   }

   @Override
   public boolean isPauseScreen() {
      return false;
   }

   @Override
   public void extractBackground(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      // Nothing: the replay stays in full view.
   }

   @Override
   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      if (!ReplayPlayer.watching()) {
         return;
      }
      this.hits.clear();
      ReplayUi.bar(g, this.minecraft, mouseX, mouseY, this.hits, this.drag);
      String keys = ReplayUi.fit(this.minecraft, KEYS, this.width - 20);
      g.text(this.font, ReplayUi.styled(keys), (this.width - ReplayUi.width(this.minecraft, keys)) / 2, this.height - 78, 0xFFD8D8E0, true);
   }

   private boolean overBar(double x, double y) {
      int bx = ReplayUi.barX(this.width);
      return x >= bx && x < bx + ReplayUi.barW(this.width) && y >= this.height - 64 && y < this.height - 8;
   }

   @Override
   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT || !ReplayPlayer.watching()) {
         return true;
      }
      for (int i = this.hits.size() - 1; i >= 0; i--) {
         if (this.hits.get(i).has(event.x(), event.y())) {
            ChatKeySounds.uiClick();
            this.hits.get(i).action().run();
            return true;
         }
      }
      if (!this.overBar(event.x(), event.y())) {
         this.onClose();
      } else if (event.y() < this.height - 64 + 22) {
         this.drag = ReplayUi.timelineTick(this.width, event.x());
      }
      return true;
   }

   @Override
   public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
      if (this.drag >= 0 && ReplayPlayer.watching()) {
         this.drag = ReplayUi.timelineTick(this.width, event.x());
      }
      return true;
   }

   @Override
   public boolean mouseReleased(MouseButtonEvent event) {
      if (this.drag >= 0) {
         ReplayPlayer.seek(this.drag);
         this.drag = -1;
      }
      return true;
   }

   @Override
   public boolean keyPressed(KeyEvent event) {
      // The other keys are read by ReplayPlayer, with or without this screen.
      if (event.key() == InputConstants.KEY_ESCAPE) {
         this.onClose();
      }
      return true;
   }

   @Override
   public void onClose() {
      this.minecraft.gui.setScreen(null);
   }
}

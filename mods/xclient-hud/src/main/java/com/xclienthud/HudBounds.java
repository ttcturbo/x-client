package com.xclienthud;

public record HudBounds(int x, int y, int w, int h) {
   public boolean contains(double mx, double my) {
      return mx >= this.x && my >= this.y && mx < this.x + this.w && my < this.y + this.h;
   }

   public HudBounds moved(int nx, int ny) {
      return new HudBounds(nx, ny, this.w, this.h);
   }
}

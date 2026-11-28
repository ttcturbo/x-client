package com.xclienthud;

public final class CrystalTracker {
   private static final int MAX = 24;
   private static final long KEEP_MS = 600L;
   private static final CrystalTracker.Mark[] MARKS = new CrystalTracker.Mark[24];
   private static int next;

   private CrystalTracker() {
   }

   public static void mark(double x, double y, double z) {
      MARKS[next] = new CrystalTracker.Mark(x, y, z, System.currentTimeMillis());
      next = (next + 1) % 24;
   }

   public static boolean wasNear(double x, double y, double z) {
      long now = System.currentTimeMillis();

      for (CrystalTracker.Mark mark : MARKS) {
         if (mark != null && now - mark.at <= 600L) {
            double dx = mark.x - x;
            double dy = mark.y - y;
            double dz = mark.z - z;
            if (dx * dx + dy * dy + dz * dz <= 9.0) {
               return true;
            }
         }
      }

      return false;
   }

   private record Mark(double x, double y, double z, long at) {
   }
}

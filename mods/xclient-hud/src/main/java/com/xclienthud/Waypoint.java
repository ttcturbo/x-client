package com.xclienthud;

import java.util.Locale;
import java.util.UUID;

public final class Waypoint {
   public final String id;
   public String name;
   public String color;
   public double x;
   public double y;
   public double z;
   public String dimension;
   public boolean death;
   public long createdAt;
   /** One of {@link WaypointIcons#IDS}. */
   public String icon;
   /** Hidden waypoints stay in the list but are not drawn in the world. */
   public boolean hidden;

   public Waypoint(String id, String name, String color, double x, double y, double z, String dimension, boolean death, long createdAt) {
      this.id = id != null && !id.isBlank() ? id : UUID.randomUUID().toString();
      this.name = name != null && !name.isBlank() ? name : "Waypoint";
      this.color = normalizeColor(color);
      this.x = x;
      this.y = y;
      this.z = z;
      this.dimension = dimension != null && !dimension.isBlank() ? dimension : "minecraft:overworld";
      this.death = death;
      this.createdAt = createdAt > 0L ? createdAt : System.currentTimeMillis();
      this.icon = death ? "skull" : "dot";
   }

   public Waypoint(String id, String name, String color, double x, double y, double z, String dimension) {
      this(id, name, color, x, y, z, dimension, false, System.currentTimeMillis());
   }

   public static Waypoint create(String name, String color, double x, double y, double z, String dimension) {
      return new Waypoint(UUID.randomUUID().toString(), name, color, x, y, z, dimension, false, System.currentTimeMillis());
   }

   public static Waypoint createDeath(String name, double x, double y, double z, String dimension) {
      return new Waypoint(UUID.randomUUID().toString(), name, "#f43f5e", x, y, z, dimension, true, System.currentTimeMillis());
   }

   public int argb() {
      return ModMenuPrefs.resolveColor(this.color);
   }

   public static String normalizeColor(String color) {
      if (color != null && !color.isBlank()) {
         String c = color.trim();
         if (c.equalsIgnoreCase("accent")) {
            return "accent";
         } else {
            return c.startsWith("#") && c.length() == 7 ? c.toLowerCase(Locale.ROOT) : "#a855f7";
         }
      } else {
         return "#a855f7";
      }
   }

   /** Center of the block the waypoint was placed in. */
   public double cx() {
      return Math.floor(this.x) + 0.5;
   }

   public double cz() {
      return Math.floor(this.z) + 0.5;
   }

   public double distanceTo(double px, double py, double pz) {
      double dx = this.cx() - px;
      double dy = this.y - py;
      double dz = this.cz() - pz;
      return Math.sqrt(dx * dx + dy * dy + dz * dz);
   }

   public String distanceLabel(double px, double py, double pz) {
      return formatDistance(this.distanceTo(px, py, pz));
   }

   /** 12m, 840m, 1.2km. */
   public static String formatDistance(double d) {
      if (d >= 10000.0) {
         return Math.round(d / 1000.0) + "km";
      }

      if (d >= 1000.0) {
         return String.format(Locale.ROOT, "%.1fkm", d / 1000.0);
      }

      return Math.round(d) + "m";
   }

   public String coordsLabel() {
      return (int)Math.floor(this.x) + ", " + (int)Math.floor(this.y) + ", " + (int)Math.floor(this.z);
   }
}

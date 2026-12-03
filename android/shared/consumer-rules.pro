# R8 rules every app using the shared module gets (Hearth, Hearth Talk).
#
# The UniFFI bindings reach the core through JNA, which finds Kotlin's
# structures, callbacks and their fields by reflection and by name: the
# bindings and JNA stay whole, or calls into the core fail at run time.
-keep class com.danvics.hearth.core.** { *; }
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class * implements com.sun.jna.Callback { *; }
-keep class * extends com.sun.jna.Structure { *; }
# JNA's desktop parts name AWT, which Android has not.
-dontwarn java.awt.**

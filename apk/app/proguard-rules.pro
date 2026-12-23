# Xenora Tool release rules.
# The app does not use reflection on its own classes; keep the crash stack
# attributes and Compose defaults. Add project-specific rules here if needed.
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# Harder to read/decompile: flatten obfuscated classes into one package and
# allow access modification for more aggressive inlining/merging.
-repackageclasses 'x'
-allowaccessmodification

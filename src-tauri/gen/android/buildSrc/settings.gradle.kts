pluginManagement {
    repositories {
        // Google's official Maven Central mirror avoids HTTP 429 rate limits on shared CI runners.
        maven { url = uri("https://maven-central.storage-download.googleapis.com/maven2") }
        google()
        gradlePluginPortal()
        mavenCentral()
    }
}

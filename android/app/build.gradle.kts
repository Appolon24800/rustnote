import java.io.File
import java.util.Properties

// Kotlin comes built into the Android Gradle plugin.
plugins {
    alias(libs.plugins.android.application)
}

// The version comes from the Cargo workspace so that the APK and the version
// `Services::app_version` reports are the same number.
val workspaceVersion: String = Regex("""(?m)^version = "([^"]+)"""")
    .find(file("../../Cargo.toml").readText())!!
    .groupValues[1]

val keystore = Properties().apply {
    val properties = rootProject.file("keystore.properties")
    if (properties.isFile) {
        properties.inputStream().use(::load)
    }
}

// Release signing: environment first, then android/keystore.properties. The
// key password defaults to the store password.
fun signing(key: String, environment: String): String? =
    System.getenv(environment) ?: keystore.getProperty(key)

class ReleaseKey(store: String, val storePassword: String, val alias: String, val keyPassword: String) {
    val store: File = rootProject.file(store)
}

val releaseKey: ReleaseKey? = run {
    val store = signing("storeFile", "RUSTNOTE_KEYSTORE_FILE")
    val storePassword = signing("storePassword", "RUSTNOTE_KEYSTORE_PASSWORD")
    val alias = signing("keyAlias", "RUSTNOTE_KEYSTORE_ALIAS")
    val keyPassword = signing("keyPassword", "RUSTNOTE_KEY_PASSWORD") ?: storePassword
    if (store == null || storePassword == null || alias == null || keyPassword == null) {
        null
    } else {
        ReleaseKey(store, storePassword, alias, keyPassword)
    }
}

android {
    namespace = "dev.appolon.rustnote"
    compileSdk = 36
    ndkVersion = "30.0.16248370"
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "dev.appolon.rustnote"
        minSdk = 26
        targetSdk = 36
        versionCode = providers.gradleProperty("versionCode").orElse("1").get().toInt()
        versionName = providers.gradleProperty("versionName").orElse(workspaceVersion).get()
    }

    signingConfigs {
        if (releaseKey != null) {
            create("release") {
                storeFile = releaseKey.store
                storePassword = releaseKey.storePassword
                keyAlias = releaseKey.alias
                keyPassword = releaseKey.keyPassword
            }
        } else {
            logger.warn(
                "No release key: set RUSTNOTE_KEYSTORE_FILE, RUSTNOTE_KEYSTORE_PASSWORD, " +
                    "RUSTNOTE_KEYSTORE_ALIAS and RUSTNOTE_KEY_PASSWORD, or fill " +
                    "android/keystore.properties. The release APK is signed with the debug key " +
                    "and is not for distribution.",
            )
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Without a release key the APK still installs, for tests.
            signingConfig = if (releaseKey != null) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
        }
    }

    buildFeatures {
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // Google's dependency record is of no use here, and F-Droid rejects it.
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }
}

// The ABIs scripts/build-android.sh built. A library left in jniLibs by an
// earlier build with other ABIs stays out of the APK.
val packagedAbis = (providers.gradleProperty("rustnote.abis").orNull ?: "arm64-v8a,x86_64")
    .split(',')
    .map(String::trim)
    .filter(String::isNotEmpty)

androidComponents {
    onVariants { variant ->
        for (abi in listOf("arm64-v8a", "x86_64").filterNot(packagedAbis::contains)) {
            variant.packaging.jniLibs.excludes.add("lib/$abi/*.so")
        }
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    // The scanner library uses androidx.core and androidx.activity without
    // declaring them.
    implementation(libs.androidx.activity)
    implementation(libs.androidx.work.runtime.ktx)
    implementation(libs.zxing.android.embedded)
}

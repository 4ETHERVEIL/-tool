package com.xenora.tool.core

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import java.security.MessageDigest

data class TamperDiagnosis(
    val reason: String,
    val packageName: String,
    val signerSha256: String?,
)

/**
 * Runtime tamper protection. Xenora Tool only runs when it keeps its official
 * package name and is signed with the Xenora release certificate. Editing,
 * repackaging, renaming, or re-signing the APK fails these checks.
 */
object AppIntegrity {
    const val EXPECTED_PACKAGE = "com.xenora.tool"
    private const val EXPECTED_SIGNER_SHA256 =
        "ca8a150e2f1554a34d4f977fe00ca3fb45e0f9e1eb2c6fbbc8deaa90d588fe9e"
    const val TAMPER_MESSAGE =
        "Aplikasi telah dimodifikasi atau bukan APK resmi Xenora Tool."

    @Volatile
    private var cached: Boolean? = null

    fun isTrusted(context: Context): Boolean {
        cached?.let { return it }
        val trusted = verify(context.applicationContext)
        cached = trusted
        return trusted
    }

    fun verify(context: Context): Boolean = diagnose(context) == null

    /** Returns tamper details for reporting to the admin panel, or null if trusted. */
    fun diagnose(context: Context): TamperDiagnosis? {
        val packageName = context.packageName
        val signer = signerSha256(context)
        val reasons = buildList {
            if (packageName != EXPECTED_PACKAGE) {
                add("Package name tidak resmi")
            }
            if (signer == null) {
                add("Sertifikat APK tidak dapat dibaca")
            } else if (!constantTimeEquals(signer, EXPECTED_SIGNER_SHA256)) {
                add("Signature APK tidak cocok dengan sertifikat resmi")
            }
        }
        if (reasons.isEmpty()) return null
        return TamperDiagnosis(
            reason = reasons.joinToString("; "),
            packageName = packageName,
            signerSha256 = signer,
        )
    }

    @Suppress("DEPRECATION")
    private fun signerSha256(context: Context): String? {
        val packageManager = context.packageManager
        return try {
            val certificate: ByteArray? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                val info = packageManager.getPackageInfo(
                    context.packageName,
                    PackageManager.GET_SIGNING_CERTIFICATES,
                )
                val signingInfo = info.signingInfo ?: return null
                val signers = if (signingInfo.hasMultipleSigners()) {
                    signingInfo.apkContentsSigners
                } else {
                    signingInfo.signingCertificateHistory
                }
                signers?.lastOrNull()?.toByteArray()
            } else {
                val info = packageManager.getPackageInfo(
                    context.packageName,
                    PackageManager.GET_SIGNATURES,
                )
                info.signatures?.lastOrNull()?.toByteArray()
            }
            certificate?.let { sha256Hex(it) }
        } catch (_: Exception) {
            null
        }
    }

    private fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        val hex = CharArray(digest.size * 2)
        val digits = "0123456789abcdef"
        digest.forEachIndexed { index, byte ->
            val value = byte.toInt() and 0xFF
            hex[index * 2] = digits[value ushr 4]
            hex[index * 2 + 1] = digits[value and 0x0F]
        }
        return String(hex)
    }

    private fun constantTimeEquals(actual: String, expected: String): Boolean {
        if (actual.length != expected.length) return false
        var difference = 0
        for (index in actual.indices) {
            val a = actual[index].lowercaseChar().code
            val b = expected[index].lowercaseChar().code
            difference = difference or (a xor b)
        }
        return difference == 0
    }
}

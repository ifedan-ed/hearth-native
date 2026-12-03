package com.danvics.hearth.platform

/**
 * Seals and opens bytes with one key. The secret store's only view of
 * cryptography, so its file format and its tests do not depend on the
 * Android Keystore (the JVM tests give it a plain key).
 */
interface Sealer {
    /** The bytes encrypted and authenticated. */
    fun seal(plain: ByteArray): ByteArray

    /** The bytes back; throws [java.security.GeneralSecurityException]
     *  when they were not sealed by this key or were changed. */
    fun open(sealed: ByteArray): ByteArray

    /** Destroys the key (a wiped device): what it sealed can never be
     *  opened again; the next seal makes a new key. A key held only in
     *  memory (the JVM tests') has nothing to destroy. */
    fun destroy() {}
}

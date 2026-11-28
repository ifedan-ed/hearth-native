package com.danvics.hearth.signin

import org.junit.Assert.assertEquals
import org.junit.Test

class FactorTest {
    @Test
    fun knownFactorsInTheAppsOrder() {
        assertEquals(listOf(Factor.Totp, Factor.BackupCode, Factor.Passkey), Factor.of(listOf("passkey", "backup_code", "sms", "totp")))
        assertEquals(emptyList<Factor>(), Factor.of(emptyList()))
    }
}

package com.orivon.remote

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import com.orivon.remote.data.OrivonClient

/** Debug builds only (CI smoke test): stores a pairing and opens the real app on a given tab. */
class SmokeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        OrivonClient(applicationContext).savePairing(
            intent.getStringExtra("endpoint") ?: "",
            intent.getStringExtra("token") ?: "",
            readOnly = false,
        )
        startActivity(
            Intent(this, MainActivity::class.java)
                .putExtra("tab", intent.getIntExtra("tab", 0))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
        )
        finish()
    }
}

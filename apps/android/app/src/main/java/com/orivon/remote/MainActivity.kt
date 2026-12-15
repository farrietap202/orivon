package com.orivon.remote

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.orivon.remote.data.AndroidUpdateStatus
import com.orivon.remote.data.OrivonClient
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val client = OrivonClient(applicationContext)
        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Color(0xFF06B6D4),
                    secondary = Color(0xFF6366F1),
                    background = Color(0xFF0B0F17),
                    surface = Color(0xFF131A26),
                )
            ) {
                OrivonRemoteApp(client)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OrivonRemoteApp(client: OrivonClient) {
    var tab by remember { mutableIntStateOf(0) }
    var statusMsg by remember { mutableStateOf("Orivon CEO v${client.appVersion}") }
    var connected by remember { mutableStateOf(false) }
    var dashboard by remember { mutableStateOf<JSONObject?>(null) }
    var projects by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var approvals by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var agents by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var hardware by remember { mutableStateOf<JSONObject?>(null) }
    var claude by remember { mutableStateOf<JSONObject?>(null) }
    var geminiImg by remember { mutableStateOf<JSONObject?>(null) }
    var calendar by remember { mutableStateOf<JSONObject?>(null) }

    var updateDialogOpen by remember { mutableStateOf(false) }
    var updateAdvancedOpen by remember { mutableStateOf(false) }
    var updateStatus by remember { mutableStateOf<AndroidUpdateStatus?>(null) }
    var updateBusy by remember { mutableStateOf(false) }
    var dialogRepo by remember { mutableStateOf(client.loadPairing().updateRepo) }
    var dialogGhToken by remember { mutableStateOf(client.loadPairing().githubToken) }

    var quickEndpoint by remember { mutableStateOf(client.loadPairing().endpoint) }
    var quickPin by remember { mutableStateOf("") }
    var quickBusy by remember { mutableStateOf(false) }
    var qrInput by remember { mutableStateOf("") }
    var reviewNote by remember { mutableStateOf("") }

    val scope = rememberCoroutineScope()

    fun refresh() {
        scope.launch {
            if (!client.isPaired()) {
                connected = false
                statusMsg = "Sin vincular — busca tu PC en Wi-Fi e ingresa el PIN de 6 dígitos"
                return@launch
            }
            try {
                statusMsg = "Sincronizando con Orivon PC..."
                dashboard = client.getJson("/api/v1/dashboard")
                val pArr = client.getArray("/api/v1/projects")
                projects = (0 until pArr.length()).map { pArr.getJSONObject(it) }
                val aArr = client.getArray("/api/v1/approvals")
                approvals = (0 until aArr.length()).map { aArr.getJSONObject(it) }
                val agArr = client.getArray("/api/v1/agents")
                agents = (0 until agArr.length()).map { agArr.getJSONObject(it) }
                hardware = client.getJson("/api/v1/hardware")
                claude = client.getJson("/api/v1/claude")
                geminiImg = client.getJson("/api/v1/gemini/images")
                calendar = client.getJson("/api/v1/calendar")
                connected = true
                val via = if (client.activeEndpoint().startsWith("https://")) "Túnel HTTPS Remoto (4G/5G)" else "Wi-Fi Local"
                statusMsg = "Conectado en vivo vía $via"
            } catch (e: Exception) {
                connected = false
                statusMsg = "Sin conexión con PC: ${e.message ?: "verifica Wi-Fi y que Orivon esté abierto"}"
            }
        }
    }

    LaunchedEffect(Unit) {
        if (client.isPaired()) {
            refresh()
        } else {
            val found = client.discoverLanServer()
            if (found != null) {
                quickEndpoint = found
                statusMsg = "PC encontrada en Wi-Fi ($found). Ingresa el PIN de 6 dígitos."
            } else {
                statusMsg = "Conecta tu PC: abre Orivon en tu PC → Seguridad → Generar PIN"
            }
        }
    }

    fun checkUpdatesNow() {
        scope.launch {
            updateBusy = true
            updateDialogOpen = true
            updateStatus = client.checkUpdates()
            updateBusy = false
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Orivon CEO Remoto", fontWeight = FontWeight.Bold) },
                actions = {
                    TextButton(onClick = { checkUpdatesNow() }) {
                        Text("Actualizar", color = Color(0xFF22D3EE))
                    }
                    IconButton(onClick = { refresh() }) {
                        Icon(Icons.Default.Refresh, contentDescription = "Sincronizar")
                    }
                }
            )
        },
        bottomBar = {
            NavigationBar {
                val items = listOf(
                    "CEO" to Icons.Default.Home,
                    "Estudio" to Icons.Default.PlayArrow,
                    "Aprobar" to Icons.Default.CheckCircle,
                    "Oficina" to Icons.Default.Person,
                    "Vincular" to Icons.Default.Settings,
                )
                items.forEachIndexed { idx, (label, icon) ->
                    NavigationBarItem(
                        selected = tab == idx,
                        onClick = { tab = idx },
                        icon = { Icon(icon, contentDescription = label) },
                        label = { Text(label) }
                    )
                }
            }
        }
    ) { pad ->
        Column(Modifier.padding(pad).padding(16.dp).fillMaxSize()) {
            Text(
                statusMsg,
                style = MaterialTheme.typography.labelMedium,
                color = if (connected) Color(0xFF10B981) else Color(0xFF22D3EE)
            )
            Spacer(Modifier.height(10.dp))

            when (tab) {
                0 -> {
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        if (!connected) {
                            item {
                                Card(Modifier.fillMaxWidth()) {
                                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Text("Conecta este celular con tu PC (Wi-Fi o Fuera de Casa 4G/5G)", fontWeight = FontWeight.Bold, color = Color(0xFF22D3EE))
                                        Text(
                                            "1. Abre Orivon en tu PC → Seguridad → Activar Acceso Remoto 4G/5G y Generar PIN\n2. En casa pulsa 'Buscar mi PC en Wi-Fi' o fuera de casa pega la URL https://....trycloudflare.com\n3. Ingresa el PIN de 6 dígitos y pulsa Conectar",
                                            style = MaterialTheme.typography.bodySmall
                                        )
                                        OutlinedButton(
                                            enabled = !quickBusy,
                                            onClick = {
                                                scope.launch {
                                                    quickBusy = true
                                                    statusMsg = "Buscando PC con Orivon en tu Wi-Fi..."
                                                    val found = client.discoverLanServer()
                                                    if (found != null) {
                                                        quickEndpoint = found
                                                        statusMsg = "¡PC encontrada en $found!"
                                                    } else {
                                                        statusMsg = "No se detectó por broadcast; escribe la IP que muestra tu PC (ej. http://192.168.1.X:47821)"
                                                    }
                                                    quickBusy = false
                                                }
                                            }
                                        ) { Text("Buscar mi PC en Wi-Fi") }
                                        OutlinedTextField(
                                            value = quickEndpoint,
                                            onValueChange = { quickEndpoint = it },
                                            label = { Text("Dirección Wi-Fi de tu PC (ej. http://192.168.1.50:47821)") },
                                            singleLine = true,
                                            modifier = Modifier.fillMaxWidth()
                                        )
                                        OutlinedTextField(
                                            value = quickPin,
                                            onValueChange = { quickPin = it },
                                            label = { Text("PIN de 6 dígitos (ej. 482-915)") },
                                            singleLine = true,
                                            modifier = Modifier.fillMaxWidth()
                                        )
                                        Button(
                                            enabled = !quickBusy && quickEndpoint.isNotBlank() && quickPin.isNotBlank(),
                                            onClick = {
                                                scope.launch {
                                                    quickBusy = true
                                                    try {
                                                        client.redeemPairingPin(quickEndpoint, quickPin)
                                                        quickPin = ""
                                                        statusMsg = "¡Vinculado con éxito!"
                                                        refresh()
                                                    } catch (e: Exception) {
                                                        statusMsg = e.message ?: "Error al vincular"
                                                    } finally {
                                                        quickBusy = false
                                                    }
                                                }
                                            }
                                        ) { Text("Conectar Ahora") }
                                    }
                                }
                            }
                        }

                        item {
                            val emergency = dashboard?.optBoolean("emergency_stop", false) ?: false
                            val gemOn = geminiImg?.optBoolean("enabled", false) ?: false
                            val gemBrainOn = geminiImg?.optBoolean("brain_enabled", false) ?: false
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    Text("Marca: ${dashboard?.optString("media_brand", "PrismaOculto")}", fontWeight = FontWeight.Bold)
                                    Text("Empleados Activos: ${dashboard?.optInt("agents_active", 0)} / ${dashboard?.optInt("agents_total", 37)}")
                                    Text("Producciones: ${dashboard?.optInt("projects_count", 0)}")
                                    Text("GPU: ${hardware?.optString("gpu_name", "Sin conectar")} (${hardware?.optString("profile", "-")})")
                                    Text("Modo Claude: ${claude?.optString("mode", "LocalOnly")}")
                                    Text("Fase Costa Rica: ${calendar?.optJSONObject("cadence")?.optString("operational_phase", "-")}")
                                    Spacer(Modifier.height(8.dp))
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Button(
                                            enabled = connected,
                                            onClick = {
                                                scope.launch {
                                                    try {
                                                        statusMsg = "Ejecutando ciclo autónomo en tu PC..."
                                                        val res = client.postJson("/api/v1/autonomy/tick", JSONObject().put("force_production", true))
                                                        statusMsg = "Ciclo listo (${res.optString("llm_provider_used")}): QA ${res.optDouble("quality_score")}/100"
                                                        refresh()
                                                    } catch (e: Exception) {
                                                        statusMsg = e.message ?: "Error ciclo autónomo"
                                                    }
                                                }
                                            }
                                        ) { Text("Operar Ahora") }
                                        Button(
                                            enabled = connected,
                                            colors = ButtonDefaults.buttonColors(
                                                containerColor = if (emergency) Color(0xFF10B981) else Color(0xFFDC2626)
                                            ),
                                            onClick = {
                                                scope.launch {
                                                    try {
                                                        client.postJson("/api/v1/security/emergency-stop", JSONObject().put("active", !emergency))
                                                        refresh()
                                                    } catch (e: Exception) {
                                                        statusMsg = e.message ?: "Error"
                                                    }
                                                }
                                            }
                                        ) { Text(if (emergency) "Reanudar" else "PARADA GLOBAL") }
                                    }
                                    Spacer(Modifier.height(4.dp))
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        OutlinedButton(
                                            enabled = connected,
                                            onClick = {
                                                scope.launch {
                                                    try {
                                                        val res = client.postJson("/api/v1/gemini/images", JSONObject().put("enabled", !gemOn))
                                                        geminiImg = res
                                                        statusMsg = "Gemini Imágenes: ${if (res.optBoolean("enabled")) "ACTIVO" else "APAGADO"}"
                                                    } catch (e: Exception) { statusMsg = e.message ?: "Error Gemini" }
                                                }
                                            }
                                        ) { Text("Gemini Img: ${if (gemOn) "ON" else "OFF"}") }
                                        OutlinedButton(
                                            enabled = connected,
                                            onClick = {
                                                scope.launch {
                                                    try {
                                                        val res = client.postJson(
                                                            "/api/v1/gemini/images",
                                                            JSONObject().put("enabled", gemOn).put("brain_enabled", !gemBrainOn)
                                                        )
                                                        geminiImg = res
                                                        statusMsg = "Gemini Cerebro: ${if (res.optBoolean("brain_enabled")) "ACTIVO" else "APAGADO"}"
                                                    } catch (e: Exception) { statusMsg = e.message ?: "Error Gemini" }
                                                }
                                            }
                                        ) { Text("Cerebro: ${if (gemBrainOn) "ON" else "OFF"}") }
                                    }
                                }
                            }
                        }
                    }
                }
                1 -> {
                    val ctx = LocalContext.current
                    if (projects.isEmpty()) {
                        Card(Modifier.fillMaxWidth()) {
                            Column(Modifier.padding(14.dp)) {
                                Text(
                                    if (connected) "Aún no hay videos producidos. Pulsa 'Operar Ahora' en la pestaña CEO."
                                    else "Vincula tu PC primero para ver y reproducir los videos del Estudio."
                                )
                            }
                        }
                    } else {
                        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            items(projects) { p ->
                                val pid = p.optString("id")
                                Card(Modifier.fillMaxWidth()) {
                                    Column(Modifier.padding(12.dp)) {
                                        Text(p.optString("title"), fontWeight = FontWeight.Bold)
                                        Text("Estado: ${p.optString("status")} • Est. Viral: ${p.optDouble("viral_prediction_score")}")
                                        Spacer(Modifier.height(6.dp))
                                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                            OutlinedButton(onClick = {
                                                ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(client.buildMediaUrl(pid, "video_16_9"))))
                                            }) { Text("Video 16:9") }
                                            OutlinedButton(onClick = {
                                                ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(client.buildMediaUrl(pid, "video_9_16"))))
                                            }) { Text("Vertical 9:16") }
                                            OutlinedButton(onClick = {
                                                ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(client.buildMediaUrl(pid, "audio"))))
                                            }) { Text("Audio") }
                                        }
                                        Spacer(Modifier.height(6.dp))
                                        OutlinedTextField(
                                            value = reviewNote,
                                            onValueChange = { reviewNote = it },
                                            label = { Text("Comentario del propietario") },
                                            modifier = Modifier.fillMaxWidth()
                                        )
                                        Spacer(Modifier.height(6.dp))
                                        Button(onClick = {
                                            scope.launch {
                                                try {
                                                    val body = JSONObject()
                                                        .put("project_id", pid)
                                                        .put("overall_score", 9).put("visual_score", 9)
                                                        .put("narrative_score", 9).put("audio_score", 8)
                                                        .put("voice_score", 8).put("pacing_score", 9)
                                                        .put("thumbnail_score", 9).put("originality_score", 9)
                                                        .put("comment", reviewNote.ifBlank { "Aprobado desde Android CEO" })
                                                        .put("is_permanent", true)
                                                    client.postJson("/api/v1/reviews/human", body)
                                                    reviewNote = ""
                                                    statusMsg = "Evaluación enviada y aprendida"
                                                } catch (e: Exception) {
                                                    statusMsg = e.message ?: "Error"
                                                }
                                            }
                                        }) { Text("Enviar Evaluación") }
                                    }
                                }
                            }
                        }
                    }
                }
                2 -> {
                    if (approvals.isEmpty()) {
                        Card(Modifier.fillMaxWidth()) {
                            Column(Modifier.padding(14.dp)) {
                                Text(if (connected) "No hay aprobaciones pendientes." else "Vincula tu PC para revisar solicitudes pendientes.")
                            }
                        }
                    } else {
                        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            items(approvals) { a ->
                                Card(Modifier.fillMaxWidth()) {
                                    Column(Modifier.padding(12.dp)) {
                                        Text(a.optString("title"), fontWeight = FontWeight.Bold)
                                        Text(a.optString("description"))
                                        Text("Estado: ${a.optString("status")}")
                                        if (a.optString("status") == "pending") {
                                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                                Button(onClick = {
                                                    scope.launch {
                                                        try {
                                                            client.postJson("/api/v1/approvals/${a.optString("id")}/resolve", JSONObject().put("approved", true))
                                                            refresh()
                                                        } catch (e: Exception) { statusMsg = e.message ?: "Error" }
                                                    }
                                                }) { Text("Aprobar") }
                                                OutlinedButton(onClick = {
                                                    scope.launch {
                                                        try {
                                                            client.postJson("/api/v1/approvals/${a.optString("id")}/resolve", JSONObject().put("approved", false))
                                                            refresh()
                                                        } catch (e: Exception) { statusMsg = e.message ?: "Error" }
                                                    }
                                                }) { Text("Rechazar") }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                3 -> {
                    var tick by remember { mutableIntStateOf(0) }
                    LaunchedEffect(Unit) {
                        while (true) {
                            delay(550L)
                            tick = (tick + 1) % 1000
                        }
                    }
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        item {
                            Card(Modifier.fillMaxWidth()) {
                                Column(Modifier.padding(12.dp)) {
                                    Text("Oficina Virtual HQ (${agents.size} Empleados)", fontWeight = FontWeight.Bold)
                                    Text("Sala única en vivo • bajo consumo", style = MaterialTheme.typography.labelSmall, color = Color(0xFF94A3B8))
                                    Spacer(Modifier.height(8.dp))
                                    Canvas(modifier = Modifier.fillMaxWidth().height(150.dp)) {
                                        drawRect(Color(0xFF0B1220))
                                        drawRoundRect(
                                            color = Color(0xFF131D2E),
                                            topLeft = Offset(6f, 6f),
                                            size = Size(size.width - 12f, size.height - 12f),
                                            cornerRadius = CornerRadius(14f, 14f)
                                        )
                                        val rw = (size.width - 28f) / 3f
                                        val rh = (size.height - 28f) / 2f
                                        val zoneColors = listOf(
                                            Color(0xFF06B6D4), Color(0xFF8B5CF6), Color(0xFFEC4899),
                                            Color(0xFFF59E0B), Color(0xFF10B981), Color(0xFF3B82F6)
                                        )
                                        for (r in 0 until 6) {
                                            val col = r % 3
                                            val row = r / 3
                                            val rx = 10f + col * (rw + 4f)
                                            val ry = 10f + row * (rh + 4f)
                                            val count = if (r == 3) 9 else if (r == 5) 8 else 5
                                            for (i in 0 until count) {
                                                val ax = rx + 16f + (i % 4) * ((rw - 24f) / 4f)
                                                val ay = ry + 20f + (i / 4) * 20f + (if ((tick + i) % 5 == 0) -3f else 0f)
                                                drawCircle(zoneColors[r], radius = 5.5f, center = Offset(ax, ay))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        items(agents) { ag ->
                            val enabled = ag.optBoolean("enabled", true)
                            Card(Modifier.fillMaxWidth()) {
                                Row(
                                    Modifier.padding(10.dp).fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween
                                ) {
                                    Column(Modifier.weight(1f)) {
                                        Text("#${ag.optInt("code")} ${ag.optString("name")}", fontWeight = FontWeight.SemiBold)
                                        Text("${ag.optString("department")} • ${ag.optString("assigned_model")}", style = MaterialTheme.typography.bodySmall)
                                    }
                                    OutlinedButton(onClick = {
                                        scope.launch {
                                            try {
                                                client.postJson("/api/v1/agents/${ag.optString("id")}/toggle", JSONObject().put("enabled", !enabled))
                                                refresh()
                                            } catch (e: Exception) { statusMsg = e.message ?: "Error" }
                                        }
                                    }) { Text(if (enabled) "Pausar" else "Activar") }
                                }
                            }
                        }
                    }
                }
                4 -> {
                    val current = client.loadPairing()
                    var endpoint by remember { mutableStateOf(current.endpoint) }
                    var remoteEp by remember { mutableStateOf(current.remoteEndpoint) }
                    var token by remember { mutableStateOf(current.token) }
                    var readOnly by remember { mutableStateOf(current.readOnly) }

                    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        item {
                            Text("Opción Rápida: Wi-Fi o Túnel HTTPS 4G/5G + PIN", fontWeight = FontWeight.Bold, color = Color(0xFF22D3EE))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                OutlinedButton(onClick = {
                                    scope.launch {
                                        val found = client.discoverLanServer()
                                        if (found != null) {
                                            endpoint = found
                                            quickEndpoint = found
                                            statusMsg = "PC encontrada: $found"
                                        } else {
                                            statusMsg = "Fuera de casa pega tu URL HTTPS (https://....trycloudflare.com)"
                                        }
                                    }
                                }) { Text("Buscar PC en Wi-Fi") }
                            }
                            OutlinedTextField(value = endpoint, onValueChange = { endpoint = it }, label = { Text("Dirección Wi-Fi Local (http://192.168.x.x:47821)") }, modifier = Modifier.fillMaxWidth())
                            OutlinedTextField(value = remoteEp, onValueChange = { remoteEp = it }, label = { Text("URL Remota 4G/5G (https://....trycloudflare.com)") }, modifier = Modifier.fillMaxWidth())
                            OutlinedTextField(value = quickPin, onValueChange = { quickPin = it }, label = { Text("PIN de 6 dígitos") }, modifier = Modifier.fillMaxWidth())
                            Button(onClick = {
                                scope.launch {
                                    try {
                                        val target = remoteEp.ifBlank { endpoint }
                                        val applied = client.redeemPairingPin(target, quickPin)
                                        endpoint = applied.endpoint; remoteEp = applied.remoteEndpoint; token = applied.token; readOnly = applied.readOnly
                                        quickPin = ""
                                        statusMsg = "¡PC vinculada por PIN (Wi-Fi + 4G/5G listo)!"
                                        refresh()
                                    } catch (e: Exception) { statusMsg = e.message ?: "Error PIN" }
                                }
                            }) { Text("Vincular con PIN") }

                            HorizontalDivider(Modifier.padding(vertical = 8.dp))
                            Text("Opción Alternativa: QR JSON o Manual", fontWeight = FontWeight.SemiBold)
                            OutlinedTextField(value = qrInput, onValueChange = { qrInput = it }, label = { Text("Pegar JSON de QR") }, modifier = Modifier.fillMaxWidth())
                            Button(onClick = {
                                try {
                                    val applied = client.applyQrJson(qrInput)
                                    endpoint = applied.endpoint; remoteEp = applied.remoteEndpoint; token = applied.token; readOnly = applied.readOnly
                                    statusMsg = "Vinculación QR guardada"
                                    refresh()
                                } catch (e: Exception) { statusMsg = e.message ?: "JSON inválido" }
                            }) { Text("Aplicar QR") }

                            OutlinedTextField(value = token, onValueChange = { token = it }, label = { Text("Token de Sesión") }, modifier = Modifier.fillMaxWidth())
                            Row {
                                Checkbox(checked = readOnly, onCheckedChange = { readOnly = it })
                                Text("Modo Solo Lectura", modifier = Modifier.padding(top = 12.dp))
                            }
                            Button(onClick = {
                                client.savePairing(endpoint, token, readOnly, current.updateRepo, current.githubToken, remoteEp)
                                statusMsg = "Configuración guardada"
                                refresh()
                            }) { Text("Guardar y Conectar") }
                        }
                    }
                }
            }
        }
    }

    if (updateDialogOpen) {
        AlertDialog(
            onDismissRequest = { updateDialogOpen = false },
            title = { Text("Actualizaciones Orivon (v${client.appVersion})") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (updateBusy) {
                        LinearProgressIndicator(Modifier.fillMaxWidth())
                        Text("Buscando actualizaciones oficiales...")
                    } else if (updateStatus != null) {
                        val st = updateStatus!!
                        if (st.error != null) {
                            Text(st.error, color = Color(0xFFEF4444), style = MaterialTheme.typography.bodySmall)
                        } else if (st.updateAvailable) {
                            Text("¡Nueva versión disponible: v${st.latestVersion}!", fontWeight = FontWeight.Bold, color = Color(0xFF10B981))
                            Text("Paquete: ${st.assetName ?: "APK"}")
                            if (st.notes.isNotBlank()) Text(st.notes, style = MaterialTheme.typography.bodySmall)
                        } else {
                            Text("Tu aplicación está al día (v${st.currentVersion}).")
                        }
                    }
                    TextButton(onClick = { updateAdvancedOpen = !updateAdvancedOpen }) {
                        Text(if (updateAdvancedOpen) "Ocultar opciones avanzadas" else "Opciones avanzadas")
                    }
                    if (updateAdvancedOpen) {
                        OutlinedTextField(
                            value = dialogRepo,
                            onValueChange = { dialogRepo = it },
                            label = { Text("Canal de Releases (opcional)") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth()
                        )
                        OutlinedTextField(
                            value = dialogGhToken,
                            onValueChange = { dialogGhToken = it },
                            label = { Text("Token (solo para repo privado propio)") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth()
                        )
                    }
                }
            },
            confirmButton = {
                val st = updateStatus
                if (st != null && st.updateAvailable && st.downloadUrl != null) {
                    Button(onClick = {
                        scope.launch {
                            updateBusy = true
                            try {
                                statusMsg = client.downloadAndTriggerApkInstall(st.downloadUrl, st.assetName ?: "orivon-update.apk")
                                updateDialogOpen = false
                            } catch (e: Exception) {
                                statusMsg = e.message ?: "Error al instalar APK"
                            } finally {
                                updateBusy = false
                            }
                        }
                    }) { Text("Descargar e Instalar") }
                } else {
                    Button(onClick = {
                        if (updateAdvancedOpen) client.saveUpdateConfig(dialogRepo, dialogGhToken)
                        checkUpdatesNow()
                    }) { Text("Buscar") }
                }
            },
            dismissButton = {
                TextButton(onClick = { updateDialogOpen = false }) { Text("Cerrar") }
            }
        )
    }
}

package com.poppy

import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.enableEdgeToEdge
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.poppy.bridge.generated.MorphException
import com.poppy.bridge.generated.PackInfo
import com.poppy.storage.PackDownloadProgress
import com.poppy.storage.PackDownloader
import com.poppy.storage.PackStorageException
import com.poppy.storage.RemotePackEntry
import com.poppy.ui.BiDiFormatting
import com.poppy.ui.MorphAnalysisContent
import com.poppy.ui.MorphLookupUiState
import com.poppy.ui.PoppyTheme
import com.poppy.ui.QuickGuideContent
import com.poppy.ui.SettingsContent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale

/**
 * Launcher companion activity for managing offline language packs, viewing dataset licenses,
 * importing `.zip` / `.poppypack` archives, and testing offline morphological lookups.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // Phase 5.1: draw behind system bars; Scaffold + PoppyTheme handle
        // WindowInsets and bar-icon appearance for the active theme.
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val app = application as PoppyApplication

        setContent {
            PoppyTheme {
                PoppyHomeScreen(
                    app = app,
                    openInputStream = { uri -> contentResolver.openInputStream(uri) },
                )
            }
        }
    }
}

private enum class PoppyHomeTab(val label: String) {
    Home("Home"),
    Guide("Guide"),
    Settings("Settings"),
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PoppyHomeScreen(
    app: PoppyApplication,
    openInputStream: (Uri) -> java.io.InputStream?,
) {
    val scope = rememberCoroutineScope()
    var selectedTab by remember { mutableStateOf(PoppyHomeTab.Home) }
    var settings by remember { mutableStateOf(app.preferences.load()) }
    var packs by remember { mutableStateOf<List<PackInfo>>(emptyList()) }
    var statusMessage by remember { mutableStateOf<String?>(null) }
    var queryText by remember { mutableStateOf("") }
    var lookupState by remember { mutableStateOf<MorphLookupUiState?>(null) }
    var isBusyWithPacks by remember { mutableStateOf(false) }
    var downloadProgress by remember { mutableStateOf<PackDownloadProgress?>(null) }
    val downloader = remember(app) { PackDownloader(app.cacheDir) }

    fun refreshPacks() {
        scope.launch {
            try {
                val engine = app.getOrOpenEngine()
                packs = withContext(Dispatchers.IO) { engine.loadedPacks() }
                statusMessage = null
            } catch (e: MorphException.PackNotFound) {
                packs = emptyList()
                statusMessage = "No language packs installed yet. Download official packs or import .poppypack.zip files below."
            } catch (e: Exception) {
                packs = emptyList()
                statusMessage = e.message ?: "Failed to load language packs."
            }
        }
    }

    fun downloadRemotePacks(targets: List<RemotePackEntry>) {
        if (targets.isEmpty() || isBusyWithPacks) return
        isBusyWithPacks = true
        scope.launch {
            val installed = mutableListOf<String>()
            val failures = mutableListOf<String>()
            try {
                val checksums = withContext(Dispatchers.IO) { downloader.fetchSha256Sums() }
                for ((idx, entry) in targets.withIndex()) {
                    statusMessage = "Downloading ${entry.displayName} (${idx + 1}/${targets.size})…"
                    try {
                        val imported = withContext(Dispatchers.IO) {
                            downloader.downloadAndImport(
                                entry = entry,
                                storage = app.packStorage,
                                expectedSha256 = checksums[entry.archiveFileName],
                                onProgress = { progress -> downloadProgress = progress },
                            )
                        }
                        installed.addAll(imported)
                    } catch (e: Exception) {
                        failures.add("${entry.displayName}: ${e.message ?: e::class.java.simpleName}")
                    }
                }
                if (installed.isNotEmpty()) {
                    val engine = app.reloadEngine()
                    packs = withContext(Dispatchers.IO) { engine.loadedPacks() }
                }
                statusMessage = when {
                    installed.isNotEmpty() && failures.isEmpty() ->
                        "Downloaded & installed: ${installed.joinToString(", ")}"
                    installed.isNotEmpty() && failures.isNotEmpty() ->
                        "Installed ${installed.joinToString(", ")}; failed: ${failures.joinToString("; ")}"
                    else ->
                        "Download failed: ${failures.joinToString("; ")}"
                }
            } finally {
                downloadProgress = null
                isBusyWithPacks = false
            }
        }
    }

    LaunchedEffect(Unit) {
        refreshPacks()
    }

    val importLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris: List<Uri> ->
        if (uris.isEmpty() || isBusyWithPacks) return@rememberLauncherForActivityResult
        isBusyWithPacks = true
        scope.launch {
            val importedAll = mutableListOf<String>()
            val failures = mutableListOf<String>()
            try {
                for ((idx, uri) in uris.withIndex()) {
                    statusMessage = "Importing archive ${idx + 1} of ${uris.size}…"
                    try {
                        val imported = withContext(Dispatchers.IO) {
                            val stream = openInputStream(uri)
                                ?: throw PackStorageException("Could not open selected archive.")
                            stream.use { app.packStorage.importPackArchive(it) }
                        }
                        importedAll.addAll(imported)
                    } catch (e: Exception) {
                        failures.add(e.message ?: e::class.java.simpleName)
                    }
                }
                if (importedAll.isNotEmpty()) {
                    val engine = app.reloadEngine()
                    packs = withContext(Dispatchers.IO) { engine.loadedPacks() }
                }
                statusMessage = when {
                    importedAll.isNotEmpty() && failures.isEmpty() ->
                        "Imported: ${importedAll.distinct().joinToString(", ")}"
                    importedAll.isNotEmpty() && failures.isNotEmpty() ->
                        "Imported ${importedAll.distinct().joinToString(", ")}; ${failures.size} failed (${failures.first()})"
                    else ->
                        "Import failed: ${failures.firstOrNull() ?: "Unknown error"}"
                }
            } finally {
                isBusyWithPacks = false
            }
        }
    }

    Scaffold(
        // Phase 5.1: explicit system-bar insets (edge-to-edge is enabled in
        // onCreate); innerPadding carries them to the scrolling content.
        contentWindowInsets = WindowInsets.systemBars,
        topBar = {
            Column {
                TopAppBar(
                    title = {
                        Text(
                            text = "Poppy",
                            fontWeight = FontWeight.Bold,
                        )
                    },
                )
                TabRow(selectedTabIndex = selectedTab.ordinal) {
                    PoppyHomeTab.entries.forEach { tab ->
                        Tab(
                            selected = selectedTab == tab,
                            onClick = { selectedTab = tab },
                            text = { Text(tab.label) },
                        )
                    }
                }
            }
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            when (selectedTab) {
                PoppyHomeTab.Guide -> {
                    QuickGuideContent(modifier = Modifier.fillMaxWidth())
                }

                PoppyHomeTab.Settings -> {
                    SettingsContent(
                        settings = settings,
                        onUpdateSettings = { updated ->
                            settings = app.preferences.save(updated)
                        },
                        onResetDefaults = {
                            settings = app.preferences.reset()
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }

                PoppyHomeTab.Home -> {
                    Card(modifier = Modifier.fillMaxWidth()) {
                        Column(
                            modifier = Modifier.padding(16.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = "System Text Selection",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "Select any word in Chrome, Notes, PDF readers, or messaging apps and tap \"Poppy\" in the selection toolbar to inspect its offline morphological breakdown.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            OutlinedButton(
                                onClick = { selectedTab = PoppyHomeTab.Guide },
                            ) {
                                Text("New to linguistics? Open Quick Guide")
                            }
                        }
                    }

                    // Installed packs section
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "Offline Language Packs (${packs.size})",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.SemiBold,
                            )
                            OutlinedButton(
                                enabled = !isBusyWithPacks,
                                onClick = {
                                    importLauncher.launch(arrayOf("application/zip", "application/octet-stream", "*/*"))
                                },
                            ) {
                                Text("Import Packs")
                            }
                        }

                        downloadProgress?.let { progress ->
                            Column(
                                modifier = Modifier.fillMaxWidth(),
                                verticalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                val detail = if (progress.totalBytes > 0L) {
                                    "${progress.stage} ${progress.packDisplayName}: ${formatBytes(progress.bytesDownloaded.toULong())} / ${formatBytes(progress.totalBytes.toULong())}"
                                } else {
                                    "${progress.stage} ${progress.packDisplayName}…"
                                }
                                Text(
                                    text = detail,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                                val fraction = progress.fraction
                                if (fraction != null) {
                                    LinearProgressIndicator(
                                        progress = { fraction },
                                        modifier = Modifier.fillMaxWidth(),
                                    )
                                } else {
                                    LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                                }
                            }
                        }

                        statusMessage?.let { msg ->
                            Text(
                                text = msg,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }

                        packs.forEach { pack ->
                            Surface(
                                shape = RoundedCornerShape(10.dp),
                                tonalElevation = 1.dp,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Column(
                                    modifier = Modifier.padding(12.dp),
                                    verticalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.SpaceBetween,
                                    ) {
                                        Text(
                                            text = "${BiDiFormatting.languageDisplayName(pack.language)} (${BiDiFormatting.languageBadgeCode(pack.language)})",
                                            style = MaterialTheme.typography.titleSmall,
                                            fontWeight = FontWeight.SemiBold,
                                        )
                                        Text(
                                            text = formatBytes(pack.sizeBytes),
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    Text(
                                        text = "v${pack.packVersion} • schema ${pack.schemaVersion}",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    Text(
                                        text = pack.licensesSummary,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }

                    // Built-in official pack downloader (prebuilt from Kaikki, UniMorph, CAMeL, Hazm, Apertium)
                    val installedLangs = packs.map { it.language }.toSet()
                    val missingEntries = PackDownloader.OFFICIAL_PACKS.filter { it.language !in installedLangs }
                    Card(modifier = Modifier.fillMaxWidth()) {
                        Column(
                            modifier = Modifier.padding(16.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = "Download Official Packs",
                                    style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                if (missingEntries.size > 1) {
                                    Button(
                                        enabled = !isBusyWithPacks,
                                        onClick = { downloadRemotePacks(missingEntries) },
                                    ) {
                                        Text("Download All (${missingEntries.size})")
                                    }
                                }
                            }
                            Text(
                                text = "Downloads prebuilt offline packs (compiled from Kaikki.org Wiktionary, UniMorph, CAMeL, Hazm & Apertium) with SHA-256 verification. Word lookups remain 100% offline.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )

                            PackDownloader.OFFICIAL_PACKS.forEach { entry ->
                                val isInstalled = entry.language in installedLangs
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = "${entry.displayName} (${entry.code.uppercase(Locale.US)}) • ${entry.approxSizeLabel}",
                                            style = MaterialTheme.typography.titleSmall,
                                            fontWeight = FontWeight.SemiBold,
                                        )
                                        Text(
                                            text = entry.datasetsNote,
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    if (isInstalled) {
                                        OutlinedButton(
                                            enabled = !isBusyWithPacks,
                                            onClick = { downloadRemotePacks(listOf(entry)) },
                                        ) {
                                            Text("Re-download")
                                        }
                                    } else {
                                        Button(
                                            enabled = !isBusyWithPacks,
                                            onClick = { downloadRemotePacks(listOf(entry)) },
                                        ) {
                                            Text("Download")
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Quick offline test lookup
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = "Test Offline Lookup",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            OutlinedTextField(
                                value = queryText,
                                onValueChange = { queryText = it },
                                placeholder = { Text("e.g. Arbeitsvertragsrecht or أفإستسقيناكموها") },
                                singleLine = true,
                                modifier = Modifier.weight(1f),
                            )
                            Button(
                                enabled = queryText.isNotBlank(),
                                onClick = {
                                    val token = queryText.trim()
                                    lookupState = MorphLookupUiState.Loading(token)
                                    scope.launch {
                                        lookupState = try {
                                            val engine = app.getOrOpenEngine()
                                            val response = withContext(Dispatchers.Default) {
                                                engine.analyze(
                                                    surface = token,
                                                    languageHint = settings.defaultLanguage,
                                                    maxParses = settings.maxParses.toUByte(),
                                                )
                                            }
                                            MorphLookupUiState.Loaded(response, 0)
                                        } catch (e: UnsatisfiedLinkError) {
                                            MorphLookupUiState.Error(
                                                title = "Native engine unavailable",
                                                detail = e.message ?: "Unable to load libmorph_uniffi.",
                                            )
                                        } catch (e: Exception) {
                                            MorphLookupUiState.Error(
                                                title = "Lookup failed",
                                                detail = e.message ?: e::class.java.simpleName,
                                            )
                                        }
                                    }
                                },
                            ) {
                                Text("Analyze")
                            }
                        }

                        lookupState?.let { current ->
                            Spacer(modifier = Modifier.height(4.dp))
                            Surface(
                                shape = RoundedCornerShape(12.dp),
                                tonalElevation = 2.dp,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                MorphAnalysisContent(
                                    state = current,
                                    onSelectParse = { idx ->
                                        val s = lookupState
                                        if (s is MorphLookupUiState.Loaded) {
                                            lookupState = s.copy(selectedParseIndex = idx)
                                        }
                                    },
                                    scrollable = false,
                                    showUniMorphTags = settings.showUniMorphTags,
                                    showLatency = settings.showLatency,
                                    modifier = Modifier.padding(16.dp),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun formatBytes(sizeBytes: ULong): String {
    val mb = sizeBytes.toDouble() / (1024.0 * 1024.0)
    return String.format(Locale.US, "%.1f MB", mb)
}

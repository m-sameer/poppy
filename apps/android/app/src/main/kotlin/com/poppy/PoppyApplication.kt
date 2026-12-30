package com.poppy

import android.app.Application
import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.MorphException
import com.poppy.services.ArabertDpService
import com.poppy.services.ArabicNeuroSymbolicPipeline
import com.poppy.services.BayanTtsService
import com.poppy.services.ByokKeyStore
import com.poppy.services.ByokMeaningService
import com.poppy.services.CamelBertSyntaxService
import com.poppy.services.ModelDownloadManager
import com.poppy.services.NativeTtsService
import com.poppy.services.OnDeviceMeaningService
import com.poppy.services.OnDeviceSlmService
import com.poppy.services.OnDeviceTranslationService
import com.poppy.settings.PoppyPreferences
import com.poppy.storage.PackStorageManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Application singleton owning [PackStorageManager] and the shared [MorphEngineBridge]
 * (`SPEC.md §7.2`).
 */
class PoppyApplication : Application() {
    lateinit var packStorage: PackStorageManager
        private set

    lateinit var preferences: PoppyPreferences
        private set

    lateinit var modelManager: ModelDownloadManager
        private set

    lateinit var bayanTts: BayanTtsService
        private set

    lateinit var nativeTts: NativeTtsService
        private set

    lateinit var arabertDp: ArabertDpService
        private set

    lateinit var camelBertSyntax: CamelBertSyntaxService
        private set

    lateinit var arabicPipeline: ArabicNeuroSymbolicPipeline
        private set

    lateinit var byokKeyStore: ByokKeyStore
        private set

    lateinit var byokMeaning: ByokMeaningService
        private set

    lateinit var onDeviceMeaning: OnDeviceMeaningService
        private set

    lateinit var onDeviceSlm: OnDeviceSlmService
        private set

    lateinit var onDeviceTranslation: OnDeviceTranslationService
        private set

    /** The current lookup, shared by the popup and the app. */
    lateinit var session: ReadingSession
        private set

    private val engineMutex = Mutex()
    @Volatile
    private var cachedEngine: MorphEngineBridge? = null

    override fun onCreate() {
        super.onCreate()
        com.poppy.ui.ScriptTypography.attachContext(this)
        packStorage = PackStorageManager.forContext(this)
        preferences = PoppyPreferences.forContext(this)
        preferences.load() // syncs ScriptTypography on startup
        modelManager = ModelDownloadManager(this)
        bayanTts = BayanTtsService(this, modelManager)
        nativeTts = NativeTtsService(this)
        arabertDp = ArabertDpService(modelManager)
        camelBertSyntax = CamelBertSyntaxService(modelManager)
        arabicPipeline = ArabicNeuroSymbolicPipeline(camelBertSyntax, arabertDp, bayanTts)
        byokKeyStore = ByokKeyStore(this)
        byokMeaning = ByokMeaningService()
        onDeviceMeaning = OnDeviceMeaningService(modelManager)
        onDeviceSlm = OnDeviceSlmService(this, modelManager)
        onDeviceTranslation = OnDeviceTranslationService()
        session = ReadingSession(this, MainScope())
    }

    /**
     * Ensures bundled packs are extracted into `filesDir/packs/` once on first run,
     * then returns the singleton [MorphEngineBridge].
     *
     * Surfaces typed [com.poppy.storage.PackStorageException] or [MorphException] errors
     * rather than swallowing failures (`AGENTS.md §6.3`).
     */
    suspend fun getOrOpenEngine(): MorphEngineBridge {
        cachedEngine?.let { return it }
        return engineMutex.withLock {
            cachedEngine?.let { return it }
            withContext(Dispatchers.IO) {
                packStorage.ensureBundledPacksExtracted()
                val engine = MorphEngineBridge(packStorage.packsRootDir.absolutePath)
                cachedEngine = engine
                engine
            }
        }
    }

    /**
     * Closes any cached engine and reopens it after new packs have been imported.
     */
    suspend fun reloadEngine(): MorphEngineBridge {
        return engineMutex.withLock {
            withContext(Dispatchers.IO) {
                cachedEngine?.close()
                cachedEngine = null
                packStorage.ensureBundledPacksExtracted()
                val engine = MorphEngineBridge(packStorage.packsRootDir.absolutePath)
                cachedEngine = engine
                engine
            }
        }
    }

    override fun onTerminate() {
        cachedEngine?.close()
        cachedEngine = null
        super.onTerminate()
    }
}

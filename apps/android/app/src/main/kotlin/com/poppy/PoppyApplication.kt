package com.poppy

import android.app.Application
import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.MorphException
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

    /** The current lookup, shared by the popup and the app. */
    lateinit var session: ReadingSession
        private set

    private val engineMutex = Mutex()
    @Volatile
    private var cachedEngine: MorphEngineBridge? = null

    override fun onCreate() {
        super.onCreate()
        packStorage = PackStorageManager.forContext(this)
        preferences = PoppyPreferences.forContext(this)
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

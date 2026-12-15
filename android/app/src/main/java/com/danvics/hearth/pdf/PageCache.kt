package com.danvics.hearth.pdf

/**
 * The page pictures' cache: least recently used out first, counted in
 * bytes ([sizeOf]), at most [capacity] bytes. Thread-safe (every call
 * locks it): the drawing thread puts, the main thread reads and trims.
 *
 * Plain Kotlin rather than android.util.LruCache, so its rules (above
 * all [trimTo], which gives memory back) are tested on the JVM.
 */
class PageCache<K : Any, V : Any>(capacity: Long, private val sizeOf: (V) -> Long) {
    private val map = LinkedHashMap<K, V>(16, 0.75f, true)
    private var size = 0L

    /** The most it holds, in bytes. */
    @get:Synchronized @set:Synchronized
    var capacity: Long = capacity
        set(value) {
            field = value
            shrink()
        }

    /** The bytes held now. */
    @get:Synchronized
    val held: Long get() = size

    /** The keys held now, least recently used first. */
    @get:Synchronized
    val keys: List<K> get() = map.keys.toList()

    @Synchronized
    operator fun get(key: K): V? = map[key]

    /** Keeps [value]; a value bigger than the whole cache is not kept. */
    @Synchronized
    fun put(key: K, value: V) {
        map.remove(key)?.let { size -= sizeOf(it) }
        val bytes = sizeOf(value)
        if (bytes > capacity) return
        map[key] = value
        size += bytes
        shrink()
    }

    /** Drops every value but those [keep] says to keep (the page in view,
     *  when Android asks for memory back). */
    @Synchronized
    fun trimTo(keep: (K) -> Boolean) {
        val it = map.entries.iterator()
        while (it.hasNext()) {
            val e = it.next()
            if (!keep(e.key)) {
                size -= sizeOf(e.value)
                it.remove()
            }
        }
    }

    @Synchronized
    fun clear() {
        map.clear()
        size = 0
    }

    private fun shrink() {
        val it = map.entries.iterator()
        while (size > capacity && it.hasNext()) {
            size -= sizeOf(it.next().value)
            it.remove()
        }
    }
}

package com.danvics.hearth.files

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import com.danvics.hearth.R
import com.danvics.hearth.core.FileList

/**
 * Files' places, as the web's Files has them: one's folders, Recent,
 * Favourites, Shared (with you, by you, links) and what is kept offline.
 * Phones show them as a row of chips at the top of Files; tablets as a
 * column beside the list.
 */
enum class Place(@StringRes val label: Int, @DrawableRes val icon: Int, val list: FileList?) {
    MyFiles(R.string.my_files, R.drawable.ic_folder, null),
    Recent(R.string.recent, R.drawable.ic_clock, FileList.RECENT),
    Favourites(R.string.favourites, R.drawable.ic_star, FileList.FAVOURITES),
    SharedWithMe(R.string.shared_with_you, R.drawable.ic_people, FileList.SHARED_WITH_ME),
    SharedByMe(R.string.shared_by_you, R.drawable.ic_people, FileList.SHARED_BY_ME),
    Links(R.string.links, R.drawable.ic_link, FileList.LINKS),
    Offline(R.string.offline_files, R.drawable.ic_on_device, null),
    ;

    /** The three tabs of Shared. */
    val shared: Boolean get() = this == SharedWithMe || this == SharedByMe || this == Links

    companion object {
        /** The places as the switcher lists them (Shared once). */
        val top = listOf(MyFiles, Recent, Favourites, SharedWithMe, Offline)

        /** Shared's tabs. */
        val sharedTabs = listOf(SharedWithMe, SharedByMe, Links)
    }
}

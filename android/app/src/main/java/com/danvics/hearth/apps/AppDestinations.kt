package com.danvics.hearth.apps

import androidx.annotation.DrawableRes
import com.danvics.hearth.R
import com.danvics.hearth.core.AppLink

/** Where a launcher app opens. */
sealed interface AppDestination {
    /** A native area of this app. */
    data object Files : AppDestination

    /**
     * Not native yet: Hearth's web screen at [path], opened signed in
     * through a one-time web ticket from the core. The core has no ticket
     * call yet, so these are not openable (see [AppDestinations.openable]);
     * when it has, a web screen takes this destination and nothing else
     * changes.
     */
    data class Web(val path: String) : AppDestination
}

/** The launcher's apps, mapped to where they open and how they look. */
object AppDestinations {
    /** Where [app] opens. */
    fun of(app: AppLink): AppDestination = when (app.id) {
        "files" -> AppDestination.Files
        else -> AppDestination.Web(app.path)
    }

    /** Whether [d] can be opened by this build. */
    fun openable(d: AppDestination): Boolean = d is AppDestination.Files

    /** [app]'s icon: the web launcher's (web/src/modules/<id>.ts). */
    @DrawableRes
    fun icon(app: AppLink): Int = when (app.id) {
        "home" -> R.drawable.ic_app_home
        "mail" -> R.drawable.ic_app_mail
        "calendar" -> R.drawable.ic_app_calendar
        "contacts" -> R.drawable.ic_app_contacts
        "tasks" -> R.drawable.ic_app_tasks
        "files" -> R.drawable.ic_app_files
        "photos" -> R.drawable.ic_app_photos
        "notes" -> R.drawable.ic_app_notes
        "deck" -> R.drawable.ic_app_deck
        "references" -> R.drawable.ic_app_references
        "appointments" -> R.drawable.ic_app_appointments
        "copilot" -> R.drawable.ic_app_copilot
        "teams" -> R.drawable.ic_app_teams
        "sites" -> R.drawable.ic_app_sites
        "pdf" -> R.drawable.ic_app_pdf
        "passwords" -> R.drawable.ic_app_passwords
        "talk" -> R.drawable.ic_app_talk
        "office" -> R.drawable.ic_app_office
        else -> R.drawable.ic_apps
    }
}

package com.danvics.hearth.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory

/**
 * Pictures from files, decoded no larger than they are drawn: Notes'
 * pictures, a capture's and a scan's pages all read through here, so a
 * 12-megapixel photo never sits in memory whole for a thumbnail.
 */
object Pictures {
    /** [path] decoded at no less than [width] pixels across where the
     *  picture has them (the largest power-of-two step down that still
     *  covers it), or null when it is not a picture. */
    fun decode(path: String, width: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        if (bounds.outWidth <= 0) return null
        var sample = 1
        while (bounds.outWidth / (sample * 2) >= width) sample *= 2
        return BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
    }
}

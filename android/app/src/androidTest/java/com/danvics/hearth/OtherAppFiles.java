package com.danvics.hearth;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.webkit.MimeTypeMap;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;

/**
 * Another app's files, as a gallery offers them (the share sheet's tests):
 * a provider of the test app's, in the test app's own process. Java, and
 * the platform's classes alone: the test app holds no Kotlin library of
 * its own (it is Hearth's, in Hearth's process). Its files are
 * content://com.danvics.hearth.test.files/&lt;folder&gt;/&lt;name&gt;, put there with
 * call(): "put" with the file's bytes, or "pipe" for one whose reading
 * lasts until "fill" gives it its bytes.
 */
public class OtherAppFiles extends ContentProvider {
    /** The extra holding a file's bytes. */
    public static final String BYTES = "bytes";

    @Override
    public boolean onCreate() {
        return true;
    }

    /** The file kept for the path "folder/name". */
    private File at(String path) {
        return new File(new File(getContext().getCacheDir(), "other-app"), path);
    }

    @Override
    public Bundle call(String method, String path, Bundle extras) {
        File file = at(path);
        try {
            if (method.equals("pipe")) {
                file.getParentFile().mkdirs();
                Os.mkfifo(file.getPath(), OsConstants.S_IRUSR | OsConstants.S_IWUSR);
            } else {
                file.getParentFile().mkdirs();
                try (FileOutputStream out = new FileOutputStream(file)) {
                    out.write(extras.getByteArray(BYTES));
                }
            }
        } catch (ErrnoException | IOException e) {
            throw new IllegalStateException(e.toString());
        }
        return Bundle.EMPTY;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(at(uri.getPath()), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String order) {
        MatrixCursor c = new MatrixCursor(new String[] {OpenableColumns.DISPLAY_NAME});
        c.addRow(new Object[] {uri.getLastPathSegment()});
        return c;
    }

    @Override
    public String getType(Uri uri) {
        String name = uri.getLastPathSegment();
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(name.lastIndexOf('.') + 1));
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        return 0;
    }
}

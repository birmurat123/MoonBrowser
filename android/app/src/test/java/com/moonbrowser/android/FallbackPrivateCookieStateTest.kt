package com.moonbrowser.android

import com.moonbrowser.android.web.FallbackPrivateCookieState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FallbackPrivateCookieStateTest {
    @Test
    fun snapshotsOnFirstPrivateTabAndWipesAfterLastCloses() {
        val st = FallbackPrivateCookieState()
        assertTrue(st.onPrivateOpened("p1"))
        assertTrue(st.dirty)
        // Second private tab must not overwrite the snapshot.
        assertFalse(st.onPrivateOpened("p2"))
        // Closing a normal tab or one private tab does not end the session.
        assertFalse(st.onTabClosed("normal"))
        assertFalse(st.onTabClosed("p1"))
        assertEquals(1, st.openPrivateCount)
        // Last private tab closes: wipe + restore.
        assertTrue(st.onTabClosed("p2"))
        assertFalse(st.dirty)
        // Next private session snapshots again.
        assertTrue(st.onPrivateOpened("p3"))
        assertTrue(st.onTabClosed("p3"))
    }
}

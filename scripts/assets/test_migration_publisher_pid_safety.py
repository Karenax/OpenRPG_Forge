"""Non-destructive PID liveness checks for the migration lock publisher."""
import os
import subprocess
import sys
import unittest
from unittest import mock
import consolidated_owner_model_migration_publisher as publisher


class PublisherPidSafetyTests(unittest.TestCase):
    @unittest.skipUnless(os.name == 'nt', 'Windows-specific process liveness')
    def test_child_survives_liveness_query_and_exited_child_is_absent(self):
        child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'],
                                 creationflags=subprocess.CREATE_NO_WINDOW,
                                 stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                 stderr=subprocess.DEVNULL)
        try:
            with mock.patch.object(publisher.os, 'kill', side_effect=AssertionError('os.kill used on Windows')):
                self.assertTrue(publisher._pid_alive(child.pid))
                self.assertIsNone(child.poll(), 'liveness query terminated its child')
        finally:
            if child.poll() is None:
                child.terminate()  # only this test-owned child
            child.wait(timeout=10)
        with mock.patch.object(publisher.os, 'kill', side_effect=AssertionError('os.kill used on Windows')):
            self.assertFalse(publisher._pid_alive(child.pid))

    @unittest.skipUnless(os.name == 'nt', 'Windows-specific process liveness')
    def test_windows_access_denied_and_wait_failure_fail_closed(self):
        import ctypes
        with mock.patch.object(ctypes, 'WinDLL') as dll, mock.patch.object(ctypes, 'get_last_error', return_value=5):
            dll.return_value.OpenProcess.return_value = None
            self.assertTrue(publisher._pid_alive(123456))
        with mock.patch.object(ctypes, 'WinDLL') as dll:
            dll.return_value.OpenProcess.return_value = 123
            dll.return_value.WaitForSingleObject.return_value = 0xffffffff
            self.assertTrue(publisher._pid_alive(123456))
            dll.return_value.CloseHandle.assert_called_once_with(123)

    @unittest.skipIf(os.name == 'nt', 'POSIX-specific signal zero')
    def test_posix_still_uses_signal_zero(self):
        with mock.patch.object(publisher.os, 'kill') as kill:
            self.assertTrue(publisher._pid_alive(os.getpid() + 100000))
            kill.assert_called_once_with(os.getpid() + 100000, 0)


if __name__ == '__main__':
    unittest.main()
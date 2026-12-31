"""Host-independent ACL/path/handle policy; not Win32 call verification."""
import unittest
from pidailey_mcp.store import StoreError
from pidailey_mcp.windows_local import (ACL,Ace,ObjectInfo,PathGuard,object_identity,
    validate_acl,path_parts,_same_path,SYSTEM,ADMINISTRATORS,TRUSTED_INSTALLER,
    DIRECTORY,FILE_ALL_ACCESS,DACL_PRESENT,DACL_PROTECTED,INHERIT_ONLY,GENERIC_ALL)

USER="S-1-5-21-111-222-333-1001"
OTHER="S-1-5-21-111-222-333-1002"
GUID="\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}\\"
SERIAL=1234
ROOT="C:\\Users\\Example\\AppData\\Local"
PRIVATE=ROOT+"\\PidaileyLocal-v3"
ACCOUNT=PRIVATE+"\\0123456789abcdef"

def private_acl(owner=USER):
    return ACL(owner,DACL_PRESENT|DACL_PROTECTED,(
        Ace(0,3,FILE_ALL_ACCESS,USER),Ace(0,3,FILE_ALL_ACCESS,SYSTEM)))

def ancestor_acl(owner=ADMINISTRATORS):
    return ACL(owner,DACL_PRESENT,(Ace(0,0,FILE_ALL_ACCESS,ADMINISTRATORS),
        Ace(0,0,0x1200A9,OTHER),Ace(0,0,0x4,OTHER),
        Ace(0,INHERIT_ONLY,GENERIC_ALL,OTHER)))

class API:
    def __init__(self):
        self.handles={};self.closed=[];self.bad={};self.files=set();self.changed=False
    def resolve_fixed_ntfs(self,drive):return GUID,SERIAL+int(self.changed)
    def open_object(self,path,directory):
        self.handles[path]=directory;return path
    def close(self,h):self.closed.append(h)
    def info(self,h):
        old=ObjectInfo(SERIAL,len(h),DIRECTORY if self.handles[h] else 0,1)
        return self.bad.get(("info",h),old)
    def final_path(self,h):return self.bad.get(("path",h),h)
    def acl(self,h):
        a=private_acl() if "PidaileyLocal-v3" in h else ancestor_acl()
        if not self.handles[h] and "PidaileyLocal-v3" in h:
            a=ACL(USER,DACL_PRESENT|DACL_PROTECTED,(Ace(0,0,FILE_ALL_ACCESS,USER),))
        return self.bad.get(("acl",h),a)

class WindowsPolicy(unittest.TestCase):
    def test_path_rejects_untrusted_forms(self):
        self.assertEqual(path_parts(ROOT),("C:\\",["Users","Example","AppData","Local"]))
        for x in ("relative", "C:relative", "\\\\server\\share", "\\\\?\\C:\\foo",
                  "C:\\bad:stream", "C:\\a\\..\\b", "C:\\con.txt", "C:\\LPT¹",
                  "C:\\name.", "C:\\name ", "C:\\a\\\\b", "C:\\control\n"):
            with self.assertRaises(StoreError,msg=repr(x)):path_parts(x)
        self.assertTrue(_same_path("C:\\Users\\Example","c:\\users\\example"))
        self.assertFalse(_same_path("C:\\Users\\Straße","C:\\Users\\Strasse"))

    def test_private_known_owner_protected_allow_only(self):
        validate_acl(private_acl(),USER,private=True,protected=True)
        cases=[ACL(OTHER,DACL_PRESENT|DACL_PROTECTED,private_acl().aces),
               ACL(USER,DACL_PRESENT,private_acl().aces),
               ACL(USER,DACL_PRESENT|DACL_PROTECTED,private_acl().aces+(Ace(0,0,1,OTHER),)),
               ACL(USER,DACL_PRESENT|DACL_PROTECTED,(Ace(1,0,1,USER),)+private_acl().aces),
               ACL(USER,DACL_PRESENT|DACL_PROTECTED,(Ace(0,0,FILE_ALL_ACCESS,USER),)),
               ACL(USER,DACL_PRESENT|DACL_PROTECTED,(Ace(0,3,0x1200A9,USER),))]
        for acl in cases:
            with self.assertRaises(StoreError):validate_acl(acl,USER,private=True,protected=True)
        validate_acl(ACL(USER,DACL_PRESENT|DACL_PROTECTED,(Ace(0,0,FILE_ALL_ACCESS,USER),)),USER,private=True,protected=True,directory=False)

    def test_ancestor_dangerous_grants_denied(self):
        validate_acl(ancestor_acl(TRUSTED_INSTALLER),USER)
        for mask in (0x40,0x10000,0x40000,0x80000,0x10,0x100,0x40000000,0x10000000):
            with self.assertRaises(StoreError):
                validate_acl(ACL(SYSTEM,DACL_PRESENT,ancestor_acl().aces+(Ace(0,0,mask,OTHER),)),USER)
        # Adding a sibling is allowed on a held ancestor; not writing executable.
        with self.assertRaises(StoreError):validate_acl(ancestor_acl(),USER,directory=False)
        with self.assertRaises(StoreError):validate_acl(ancestor_acl(OTHER),USER)
        with self.assertRaises(StoreError):validate_acl(ACL(USER,0,()),USER)

    def test_link_volume_reparse_and_file_id_policy(self):
        self.assertEqual(object_identity(ObjectInfo(SERIAL,7,DIRECTORY,1),serial=SERIAL,directory=True),(SERIAL,7))
        for obj,directory in [(ObjectInfo(SERIAL,7,DIRECTORY|0x400,1),True),(ObjectInfo(SERIAL+1,7,DIRECTORY,1),True),
                              (ObjectInfo(SERIAL,0,DIRECTORY,1),True),(ObjectInfo(SERIAL,7,0,2),False),
                              (ObjectInfo(SERIAL,7,DIRECTORY,1),False)]:
            with self.assertRaises(StoreError):object_identity(obj,serial=SERIAL,directory=directory)

    def test_guard_keeps_handles_and_rejects_mutation(self):
        api=API()
        with PathGuard(api,USER,ACCOUNT) as guard:
            guard.open(PRIVATE,directory=True,private=True,protected=True)
            guard.open(ACCOUNT,directory=True,private=True,protected=True)
            self.assertEqual(api.closed,[])
            guard.recheck()
            exact=GUID.rstrip("\\")+"\\Users\\Example\\AppData\\Local\\PidaileyLocal-v3"
            api.bad[("acl",exact)]=ACL(USER,DACL_PRESENT|DACL_PROTECTED,private_acl().aces+(Ace(0,0,1,OTHER),))
            with self.assertRaises(StoreError):guard.recheck()
        self.assertEqual(set(api.closed),set(api.handles))
        self.assertEqual(len(api.closed),len(set(api.closed)))

    def test_guard_rejects_changed_path_volume_and_alias(self):
        api=API()
        with PathGuard(api,USER,ACCOUNT) as guard:
            handle=guard.open(ACCOUNT,directory=True,private=True,protected=True)
            api.bad[("path",handle)]=handle+"-different"
            with self.assertRaises(StoreError):guard.recheck()
            del api.bad[("path",handle)]
            api.changed=True
            with self.assertRaises(StoreError):guard.recheck()

if __name__=="__main__":
    unittest.main()

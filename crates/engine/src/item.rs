//! `ISettingItem`: the interface every Windows settings handler gives out. It is not documented by Microsoft; the order of the
//! methods is the one public reverse engineering agrees on, and `QueryInterface` for its IID is what proves a handler has it.

use std::ffi::c_void;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_core::{HRESULT, HSTRING, IInspectable, IInspectable_Vtbl, Interface, PCWSTR, Result, s};

windows_core::imp::define_interface!(ISettingItem, ISettingItem_Vtbl, 0x40c037cc_d8bf_489e_8697_d66baa3221bf);
windows_core::imp::interface_hierarchy!(ISettingItem, windows_core::IUnknown, IInspectable);

impl windows_core::RuntimeType for ISettingItem {
    const SIGNATURE: windows_core::imp::ConstBuffer = windows_core::imp::ConstBuffer::for_interface::<Self>();
}

type Get<T> = unsafe extern "system" fn(*mut c_void, *mut T) -> HRESULT;
type Named = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
type SetNamed = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;

#[repr(C)]
#[allow(non_camel_case_types)]
pub struct ISettingItem_Vtbl {
    pub base__: IInspectable_Vtbl,
    id: Get<*mut c_void>,
    kind: Get<i32>,
    is_set_by_group_policy: Get<bool>,
    is_enabled: Get<bool>,
    is_applicable: Get<bool>,
    description: Get<*mut c_void>,
    is_updating: Get<bool>,
    get_value: Named,
    set_value: SetNamed,
    get_property: Named,
    set_property: SetNamed,
}

macro_rules! getter {
    ($name:ident, $t:ty) => {
        pub fn $name(&self) -> Result<$t> {
            let mut v = <$t>::default();
            unsafe { (Interface::vtable(self).$name)(self.as_raw(), &mut v).ok()? };
            Ok(v)
        }
    };
}

impl ISettingItem {
    getter!(kind, i32);
    getter!(is_set_by_group_policy, bool);
    getter!(is_enabled, bool);
    getter!(is_applicable, bool);
    getter!(is_updating, bool);

    pub fn id(&self) -> Result<HSTRING> {
        let mut v = std::ptr::null_mut();
        unsafe {
            (Interface::vtable(self).id)(self.as_raw(), &mut v).ok()?;
            Ok(std::mem::transmute::<*mut c_void, HSTRING>(v))
        }
    }

    pub fn description(&self) -> Result<HSTRING> {
        let mut v = std::ptr::null_mut();
        unsafe {
            (Interface::vtable(self).description)(self.as_raw(), &mut v).ok()?;
            Ok(std::mem::transmute::<*mut c_void, HSTRING>(v))
        }
    }

    pub fn value(&self, name: &str) -> Result<Option<IInspectable>> {
        self.named(Interface::vtable(self).get_value, name)
    }

    pub fn property(&self, name: &str) -> Result<Option<IInspectable>> {
        self.named(Interface::vtable(self).get_property, name)
    }

    fn named(&self, f: Named, name: &str) -> Result<Option<IInspectable>> {
        let name = HSTRING::from(name);
        let mut out = std::ptr::null_mut();
        unsafe {
            f(self.as_raw(), std::mem::transmute_copy(&name), &mut out).ok()?;
            Ok((!out.is_null()).then(|| IInspectable::from_raw(out)))
        }
    }

    pub fn set_value(&self, name: &str, v: &IInspectable) -> Result<()> {
        let name = HSTRING::from(name);
        unsafe { (Interface::vtable(self).set_value)(self.as_raw(), std::mem::transmute_copy(&name), v.as_raw()).ok() }
    }
}

type GetSetting = unsafe extern "system" fn(*mut c_void, *mut *mut c_void, *mut c_void) -> HRESULT;

/// Asks the handler `dll` (a full path from the SettingId key) for the setting `id`.
pub fn open(dll: &str, id: &str) -> Result<ISettingItem> {
    unsafe {
        let path = HSTRING::from(dll);
        let module = LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let f = GetProcAddress(module, s!("GetSetting")).ok_or_else(windows_core::Error::from_thread)?;
        let f: GetSetting = std::mem::transmute(f);
        let id = HSTRING::from(id);
        let mut out = std::ptr::null_mut();
        f(std::mem::transmute_copy(&id), &mut out, std::ptr::null_mut()).ok()?;
        if out.is_null() {
            return Err(windows_core::Error::from_hresult(HRESULT(0x80004005u32 as i32)));
        }
        IInspectable::from_raw(out).cast::<ISettingItem>()
    }
}

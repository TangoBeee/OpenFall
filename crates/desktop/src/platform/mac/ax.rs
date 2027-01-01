use super::*;

#[derive(Clone)]
pub(super) struct Element(pub(super) CFType);
impl Element {
    pub(super) fn raw(&self) -> AXUIElementRef {
        self.0.as_CFTypeRef() as AXUIElementRef
    }
    pub(super) fn from(value: CFType) -> Option<Self> {
        (value.type_of() == unsafe { AXUIElementGetTypeID() }).then_some(Self(value))
    }
    pub(super) fn app(pid: i32) -> Option<Self> {
        let raw = unsafe { AXUIElementCreateApplication(pid) };
        (!raw.is_null()).then(|| Self(unsafe { CFType::wrap_under_create_rule(raw.cast()) }))
    }
    pub(super) fn get(&self, name: &str) -> Option<CFType> {
        let mut out = ptr::null();
        let key = CFString::new(name);
        let code = unsafe { AXUIElementCopyAttributeValue(self.raw(), key.as_concrete_TypeRef(), &mut out) };
        (code == 0 && !out.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(out) })
    }
    pub(super) fn string(&self, name: &str) -> Option<String> {
        self.get(name)?.downcast_into::<CFString>().map(|s| s.to_string())
    }
    /// Where it is now: x, y, width, height.
    pub(super) fn rect(&self) -> Option<[f64; 4]> {
        let at: CGPoint = axvalue(&self.get("AXPosition"), kAXValueTypeCGPoint)?;
        let size: CGPoint = axvalue(&self.get("AXSize"), kAXValueTypeCGSize)?;
        Some([at.x, at.y, size.x, size.y])
    }
    /// One IPC round trip for many attributes. Missing values come back as None.
    pub(super) fn many(&self, keys: &CFArray<CFString>, n: usize) -> Vec<Option<CFType>> {
        let mut out: core_foundation::array::CFArrayRef = ptr::null();
        let status = unsafe {
            AXUIElementCopyMultipleAttributeValues(self.raw(), keys.as_concrete_TypeRef(), 0, &mut out as *mut _ as *mut _)
        };
        if status != 0 || out.is_null() {
            return vec![None; n];
        }
        let values: CFArray = unsafe { CFArray::wrap_under_create_rule(out) };
        let axvalue = unsafe { AXValueGetTypeID() };
        (0..n)
            .map(|i| {
                let v = values.get(i as isize)?;
                if (*v).is_null() {
                    return None;
                }
                let obj = unsafe { CFType::wrap_under_get_rule(*v) };
                // Errors are encoded as AXValue of type AXError.
                if obj.type_of() == axvalue && unsafe { AXValueGetType(obj.as_CFTypeRef() as _) } == kAXValueTypeAXError {
                    return None;
                }
                Some(obj)
            })
            .collect()
    }
    /// What lies at this point of the app's windows, on top of all else there.
    pub(super) fn under(&self, x: f64, y: f64) -> Option<Self> {
        let mut out: AXUIElementRef = ptr::null_mut();
        let code = unsafe { AXUIElementCopyElementAtPosition(self.raw(), x as f32, y as f32, &mut out) };
        (code == 0 && !out.is_null()).then(|| Self(unsafe { CFType::wrap_under_create_rule(out.cast()) }))
    }
    pub(super) fn children(&self) -> Vec<Self> {
        self.elements("AXChildren")
    }
    pub(super) fn elements(&self, name: &str) -> Vec<Self> {
        let Some(array) = self.get(name).and_then(|v| v.downcast_into::<CFArray>()) else {
            return vec![];
        };
        array
            .iter()
            .filter(|v| !(**v).is_null())
            .filter_map(|v| Self::from(unsafe { CFType::wrap_under_get_rule(*v) }))
            .collect()
    }
    pub(super) fn set(&self, name: &str, value: &CFType) -> i32 {
        let key = CFString::new(name);
        unsafe { AXUIElementSetAttributeValue(self.raw(), key.as_concrete_TypeRef(), value.as_CFTypeRef()) }
    }
    pub(super) fn act(&self, action: &str) -> i32 {
        let a = CFString::new(action);
        unsafe { AXUIElementPerformAction(self.raw(), a.as_concrete_TypeRef()) }
    }
    /// Is this something to write into?
    pub(super) fn writes(&self) -> bool { matches!(self.string("AXRole").as_deref(), Some("AXTextField" | "AXTextArea" | "AXComboBox")) }
    pub(super) fn format_at(&self, text: &str, range: std::ops::Range<usize>) -> Result<crate::engine::session::TextFormat> {
        use crate::engine::session::TextFormat;
        extern "C" {
            fn CFAttributedStringGetTypeID() -> usize;
            fn CFAttributedStringGetLength(s: CFTypeRef) -> isize;
            fn CFAttributedStringGetAttributes(s: CFTypeRef, index: isize, effective: *mut isize) -> CFTypeRef;
        }
        let mut names = ptr::null();
        if unsafe { AXUIElementCopyParameterizedAttributeNames(self.raw(), &mut names) } != 0 || names.is_null() {
            return Err("Cannot check text attributes.".into());
        }
        let names: CFArray<CFString> = unsafe { CFArray::wrap_under_create_rule(names) };
        if !names.iter().any(|n| *n == "AXAttributedStringForRange") { return Ok(TextFormat::Unavailable); }
        let prefix = &text[..range.start];
        let sample = if range.is_empty() {
            if let Some((at,_)) = prefix.char_indices().next_back() { at..range.start }
            else { 0..text.chars().next().ok_or("No text run.")?.len_utf8() }
        } else { range };
        let raw = [text[..sample.start].encode_utf16().count() as isize, text[sample].encode_utf16().count() as isize];
        let key = CFString::new("AXAttributedStringForRange");
        unsafe {
            let v = AXValueCreate(4, raw.as_ptr().cast());
            if v.is_null() { return Err("Cannot check text range.".into()); }
            let param = CFType::wrap_under_create_rule(v.cast());
            let mut out = ptr::null();
            if AXUIElementCopyParameterizedAttributeValue(self.raw(), key.as_concrete_TypeRef(), param.as_CFTypeRef(), &mut out) != 0 || out.is_null() {
                return Err("Cannot check text attributes.".into());
            }
            let value = CFType::wrap_under_create_rule(out);
            if value.type_of() != CFAttributedStringGetTypeID() || CFAttributedStringGetLength(out) != raw[1] {
                return Err("Incomplete text attributes.".into());
            }
            let mut run = [0isize; 2];
            let attrs = CFAttributedStringGetAttributes(out, 0, run.as_mut_ptr());
            if attrs.is_null() || run != [0,raw[1]] { return Err("Selection has mixed formatting.".into()); }
            Ok(TextFormat::Attributes(CFType::wrap_under_get_rule(attrs)))
        }
    }
    pub(super) fn plain_text_field(&self) -> bool {
        if self.string("AXRole").as_deref() != Some("AXTextField") || !self.settable("AXSelectedText") { return false; }
        let mut out: core_foundation::array::CFArrayRef = ptr::null();
        if unsafe { AXUIElementCopyParameterizedAttributeNames(self.raw(), &mut out) } != 0 || out.is_null() { return false; }
        let names: CFArray<CFString> = unsafe { CFArray::wrap_under_create_rule(out) };
        !names.iter().any(|n| n.to_string().contains("AttributedString") || *n == "AXRTFForRange")
    }
    /// Does it say that it can be pressed?
    pub(super) fn presses(&self) -> bool {
        let mut out: core_foundation::array::CFArrayRef = ptr::null();
        if unsafe { AXUIElementCopyActionNames(self.raw(), &mut out) } != 0 || out.is_null() { return false; }
        let names: CFArray<CFString> = unsafe { CFArray::wrap_under_create_rule(out) };
        names.iter().any(|n| *n == "AXPress")
    }
    pub(super) fn is(&self, name: &str) -> bool { self.get(name).and_then(|v| v.downcast::<core_foundation::boolean::CFBoolean>()).is_some_and(bool::from) }
    pub(super) fn settable(&self, name: &str) -> bool {
        let mut set = 0;
        let key = CFString::new(name);
        unsafe { AXUIElementIsAttributeSettable(self.raw(), key.as_concrete_TypeRef(), &mut set) == 0 && set != 0 }
    }
    pub(super) fn pid(&self) -> Option<i32> {
        let mut pid = 0;
        (unsafe { AXUIElementGetPid(self.raw(), &mut pid) } == 0 && pid > 0).then_some(pid)
    }
}

pub(super) fn text(v: &Option<CFType>) -> Option<String> {
    let v = v.as_ref()?;
    if let Some(s) = v.downcast::<CFString>() {
        return Some(s.to_string());
    }
    if let Some(n) = v.downcast::<CFNumber>() {
        return n.to_f64().map(|f| if f.fract() == 0. { format!("{}", f as i64) } else { format!("{f}") });
    }
    None
}
/// The address that a link holds.
pub(super) fn address(v: &Option<CFType>) -> Option<String> {
    Some(v.as_ref()?.downcast::<core_foundation::url::CFURL>()?.get_string().to_string()).filter(|a| !a.is_empty())
}
pub(super) fn truth(v: &Option<CFType>) -> bool {
    v.as_ref().and_then(|v| v.downcast::<CFBoolean>()).is_some_and(bool::from)
}
pub(super) fn axvalue<T: Default>(v: &Option<CFType>, kind: u32) -> Option<T> {
    let v = v.as_ref()?;
    if v.type_of() != unsafe { AXValueGetTypeID() } {
        return None;
    }
    let mut out = T::default();
    unsafe { AXValueGetValue(v.as_CFTypeRef() as _, kind, &mut out as *mut T as *mut c_void) }.then_some(out)
}

pub(super) fn simple_role(role: &str, subrole: Option<&str>) -> &'static str {
    if subrole == Some("AXSearchField") {
        return "searchfield";
    }
    match role {
        "AXButton" => "button",
        "AXLink" => "link",
        "AXTextField" => "textfield",
        "AXTextArea" => "textarea",
        "AXComboBox" => "combobox",
        "AXStaticText" => "text",
        "AXHeading" => "heading",
        "AXCheckBox" => if subrole == Some("AXSwitch") { "switch" } else { "checkbox" },
        "AXRadioButton" => if subrole == Some("AXTabButton") { "tab" } else { "radio" },
        "AXPopUpButton" => "popup",
        "AXMenuButton" => "menubutton",
        "AXMenuItem" => "menuitem",
        "AXMenuBarItem" => "menu",
        "AXDisclosureTriangle" => "disclosure",
        "AXSlider" => "slider",
        "AXIncrementor" => "stepper",
        "AXRow" => "row",
        "AXCell" => "cell",
        "AXImage" => "image",
        "AXColorWell" => "colorwell",
        "AXDateField" => "datefield",
        _ => "",
    }
}

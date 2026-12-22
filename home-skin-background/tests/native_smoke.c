/* Standalone test process: it never opens or modifies an installed game. */
typedef unsigned long DWORD;
typedef unsigned long long SIZE_T;
typedef void *HANDLE;
typedef void *HMODULE;
__declspec(dllimport) HMODULE __stdcall LoadLibraryA(const char *);
__declspec(dllimport) void *__stdcall GetProcAddress(HMODULE, const char *);
__declspec(dllimport) void __stdcall Sleep(DWORD);
__declspec(dllimport) HANDLE __stdcall GetStdHandle(DWORD);
__declspec(dllimport) int __stdcall WriteFile(HANDLE, const void *, DWORD, DWORD *, void *);
__declspec(dllimport) HANDLE __stdcall CreateFileA(const char *, DWORD, DWORD, void *, DWORD, DWORD, HANDLE);
__declspec(dllimport) DWORD __stdcall GetFileSize(HANDLE, DWORD *);
__declspec(dllimport) int __stdcall ReadFile(HANDLE, void *, DWORD, DWORD *, void *);
__declspec(dllimport) int __stdcall CloseHandle(HANDLE);
__declspec(dllimport) HANDLE __stdcall GetProcessHeap(void);
__declspec(dllimport) void *__stdcall HeapAlloc(HANDLE, DWORD, SIZE_T);
__declspec(dllimport) void __stdcall ExitProcess(DWORD);

typedef int (__cdecl *load_fn)(void *, const char *, SIZE_T, const char *);
typedef int (__cdecl *game_load_fn)(void *, const char *, int, const char *);
typedef int (__cdecl *pcall_fn)(void *, int, int, int);
typedef const char *(__cdecl *string_fn)(void *, int, SIZE_T *);
static SIZE_T length(const char *s) { SIZE_T n=0; while(s[n]) n++; return n; }
static void print(const char *s) { DWORD written; WriteFile(GetStdHandle((DWORD)-11),s,(DWORD)length(s),&written,0); }
static void fail(const char *stage, void *state, string_fn string) {
    print(stage);
    if(state && string) { const char *message=string(state,-1,0); if(message) {print(": ");print(message);} }
    print("\r\n"); ExitProcess(1);
}
static char *read_all(const char *path, DWORD *size) {
    HANDLE file=CreateFileA(path,0x80000000,1,0,3,0,0);
    if(file==(HANDLE)-1) return 0;
    *size=GetFileSize(file,0);
    char *data=(char *)HeapAlloc(GetProcessHeap(),0,*size);
    DWORD actual=0;
    int ok=data && ReadFile(file,data,*size,&actual,0) && actual==*size;
    CloseHandle(file);
    return ok?data:0;
}

void mainCRTStartup(void) {
    HMODULE lua=LoadLibraryA("tolua.dll");
    if(!lua) fail("cannot load native Lua runtime",0,0);
    load_fn load=(load_fn)GetProcAddress(lua,"luaL_loadbuffer");
    game_load_fn game_load=(game_load_fn)GetProcAddress(lua,"tolua_loadbuffer");
    pcall_fn call=(pcall_fn)GetProcAddress(lua,"lua_pcall");
    string_fn string=(string_fn)GetProcAddress(lua,"lua_tolstring");
    void *(__cdecl *newstate)(void)=(void *(__cdecl *)(void))GetProcAddress(lua,"luaL_newstate");
    void (__cdecl *openlibs)(void *)=(void (__cdecl *)(void *))GetProcAddress(lua,"luaL_openlibs");
    void (__cdecl *close)(void *)=(void (__cdecl *)(void *))GetProcAddress(lua,"lua_close");
    void (__cdecl *setfield)(void *,int,const char *)=(void (__cdecl *)(void *,int,const char *))GetProcAddress(lua,"lua_setfield");
    if(!load||!game_load||!call||!string||!newstate||!openlibs||!close||!setfield) fail("missing Lua API",0,0);
    unsigned char original_entry[14];
    for(int i=0;i<14;i++) original_entry[i]=((unsigned char *)load)[i];
    HMODULE hook=LoadLibraryA("ultimate-skip-hook.dll");
    if(!hook) fail("cannot load candidate DLL",0,0);
    unsigned int (__cdecl *hits)(void)=(unsigned int (__cdecl *)(void))GetProcAddress(hook,"ultimate_hook_hits");
    const char *(__cdecl *build)(void)=(const char *(__cdecl *)(void))GetProcAddress(hook,"home_background_build");
    if(!hits||!build) fail("missing candidate exports",0,0);
    int installed=0;
    for(int i=0;i<400;i++) {
        if(((unsigned char *)game_load)[0]==0xff && ((unsigned char *)game_load)[1]==0x25) {installed=1;break;}
        Sleep(5);
    }
    if(!installed) fail("native runtime version did not match",0,0);
    for(int i=0;i<14;i++) if(original_entry[i]!=((unsigned char *)load)[i]) fail("direct Lua API changed",0,0);
    void *state=newstate();
    if(!state) fail("cannot create Lua state",0,0);
    openlibs(state);
    DWORD size=0;
    char *data=read_all("setup.lua",&size);
    if(!data||load(state,data,size,"setup")||call(state,0,0,0)) fail("setup",state,string);
    data=read_all("main_original.luao",&size);
    if(!data||load(state,data,size,"direct original")||call(state,0,0,0)||hits()!=0) fail("direct module path",state,string);
    static const char *files[]={"battle_original.luao","settings_original.luao","main_original.luao","thumbnail_original.luao"};
    static const char *names[]={"FightSkillComp","SettingsGraphicsView","MainHeroView","MainThumbnailHeroView"};
    for(int i=0;i<4;i++) {
        data=read_all(files[i],&size);
        if(!data||game_load(state,data,(int)size,names[i])||call(state,0,1,0)) fail(names[i],state,string);
        setfield(state,-10002,names[i]);
        if(hits()!=(unsigned int)(i+1)) fail("unexpected module replacement count",0,0);
    }
    const char *unrelated="return 123";
    if(game_load(state,unrelated,(int)length(unrelated),"unrelated")||call(state,0,0,0)||hits()!=4) fail("unrelated module path",state,string);
    data=read_all("checks.lua",&size);
    if(!data||load(state,data,size,"checks")||call(state,0,0,0)) fail("candidate checks",state,string);
    close(state);
    print(build()); print("\r\nNative Lua smoke test passed: four exact modules, original Lua API, unrelated module, lifecycle checks\r\n");
    ExitProcess(0);
}

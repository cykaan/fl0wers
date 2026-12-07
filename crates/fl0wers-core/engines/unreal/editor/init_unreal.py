# SPDX-License-Identifier: MIT
# Unreal runs this file at editor start-up when it sits in <Project>/Content/Python/.
# It adds a "Fl0wers" menu to the editor's top bar.
import unreal


def _add_menu():
    menus = unreal.ToolMenus.get()
    main = menus.find_menu("LevelEditor.MainMenu")
    if main is None:
        return
    sub = main.add_sub_menu(main.get_name(), "Fl0wers", "Fl0wers", "Fl0wers", "Build levels from real places")
    entry = unreal.ToolMenuEntry(name="Fl0wersFetch", type=unreal.MultiBlockType.MENU_ENTRY)
    entry.set_label("Gerçek bir yeri getir... (Fetch a real place)")
    entry.set_tool_tip("Bir yer adı ya da koordinat yazın; Fl0wers bölgeyi kurup bu bölüme yerleştirir.")
    entry.set_string_command(
        unreal.ToolMenuStringCommandType.PYTHON, "", "import fl0wers_panel; fl0wers_panel.open_panel()"
    )
    sub.add_menu_entry("Fl0wers", entry)
    world = unreal.ToolMenuEntry(name="Fl0wersNewWorld", type=unreal.MultiBlockType.MENU_ENTRY)
    world.set_label("Yeni açık dünya haritası (New open-world map)")
    world.set_tool_tip("World Partition haritası açar ve başlangıç noktasını sıfırlar; uzak kareler yüklenmez.")
    world.set_string_command(
        unreal.ToolMenuStringCommandType.PYTHON, "", "import fl0wers_panel; fl0wers_panel.new_world()"
    )
    sub.add_menu_entry("Fl0wers", world)
    menus.refresh_all_widgets()


try:
    _add_menu()
except Exception as e:  # never block the editor from starting
    unreal.log_warning("[Fl0wers] menu not added: %s" % e)

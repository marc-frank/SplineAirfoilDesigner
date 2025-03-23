"""
Airfoil list widget module for SplineAirfoilDesigner.

This module contains the AirfoilListWidget class which provides the left panel
with the list of airfoils and their visibility toggles.
"""

from PyQt5.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QListWidget, 
                             QListWidgetItem, QCheckBox, QLabel, QMenu,
                             QAction, QPushButton, QToolBar)
from PyQt5.QtCore import Qt, pyqtSignal
from PyQt5.QtGui import QKeySequence

class AirfoilListItemWidget(QWidget):
    """Custom widget for items in the airfoil list with visibility toggle"""
    
    visibility_changed = pyqtSignal(str, bool)
    
    def __init__(self, airfoil_name):
        super().__init__()
        self.airfoil_name = airfoil_name
        
        layout = QHBoxLayout()
        layout.setContentsMargins(2, 2, 2, 2)
        self.setLayout(layout)
        
        # Visibility checkbox
        self.visibility_checkbox = QCheckBox()
        self.visibility_checkbox.setChecked(True)
        self.visibility_checkbox.stateChanged.connect(self.on_visibility_changed)
        
        # Airfoil name label
        self.name_label = QLabel(airfoil_name)
        
        layout.addWidget(self.visibility_checkbox)
        layout.addWidget(self.name_label, 1)  # Label takes remaining space
    
    def on_visibility_changed(self, state):
        self.visibility_changed.emit(self.airfoil_name, state == Qt.Checked)

class AirfoilListWidget(QWidget):
    """Widget for the list of airfoils on the left side of the main window"""
    
    airfoil_selected = pyqtSignal(str)
    airfoil_visibility_changed = pyqtSignal(str, bool)
    airfoil_delete_requested = pyqtSignal(str)
    new_airfoil_requested = pyqtSignal()
    
    def __init__(self):
        super().__init__()
        self.layout = QVBoxLayout()
        self.setLayout(self.layout)
        
        # Add a toolbar for quick actions
        toolbar = QToolBar()
        new_action = QAction("New", self)
        new_action.setShortcut(QKeySequence("Ctrl+N"))
        new_action.triggered.connect(self.on_new_airfoil)
        toolbar.addAction(new_action)
        
        delete_action = QAction("Delete", self)
        delete_action.setShortcut(QKeySequence("Delete"))
        delete_action.triggered.connect(self.on_delete_airfoil)
        toolbar.addAction(delete_action)
        
        self.layout.addWidget(toolbar)
        
        # Title label
        self.label = QLabel("Airfoils")
        self.label.setStyleSheet("font-weight: bold; font-size: 14px;")
        self.layout.addWidget(self.label)
        
        # List widget
        self.list_widget = QListWidget()
        self.list_widget.setSelectionMode(QListWidget.SingleSelection)
        self.list_widget.currentItemChanged.connect(self.on_selection_changed)
        self.list_widget.setContextMenuPolicy(Qt.CustomContextMenu)
        self.list_widget.customContextMenuRequested.connect(self.show_context_menu)
        self.layout.addWidget(self.list_widget)
        
        # Dictionary to keep track of custom widgets by airfoil name
        self.item_widgets = {}
    
    def show_context_menu(self, pos):
        """Show a context menu for the selected airfoil"""
        current = self.list_widget.currentItem()
        if not current:
            return
            
        widget = self.list_widget.itemWidget(current)
        if not widget:
            return
            
        menu = QMenu(self)
        
        # Add actions
        rename_action = menu.addAction("Rename")
        duplicate_action = menu.addAction("Duplicate")
        menu.addSeparator()
        delete_action = menu.addAction("Delete")
        
        # Show the menu and get the selected action
        action = menu.exec_(self.list_widget.mapToGlobal(pos))
        
        # Handle the selected action
        if action == delete_action:
            self.on_delete_airfoil()
        elif action == rename_action:
            self.on_rename_airfoil(widget.airfoil_name)
        elif action == duplicate_action:
            self.on_duplicate_airfoil(widget.airfoil_name)
    
    def on_new_airfoil(self):
        """Signal that a new airfoil should be created"""
        self.new_airfoil_requested.emit()
        
    def on_delete_airfoil(self):
        """Delete the currently selected airfoil"""
        current = self.list_widget.currentItem()
        if current:
            widget = self.list_widget.itemWidget(current)
            if widget:
                self.airfoil_delete_requested.emit(widget.airfoil_name)
    
    def on_rename_airfoil(self, airfoil_name):
        """Signal that an airfoil should be renamed (placeholder)"""
        # This would be implemented by connecting to a dialog
        pass
        
    def on_duplicate_airfoil(self, airfoil_name):
        """Signal that an airfoil should be duplicated (placeholder)"""
        # This would be implemented in the main window
        pass
    
    def add_airfoil(self, airfoil_name):
        """Add an airfoil to the list with visibility toggle"""
        item = QListWidgetItem()
        self.list_widget.addItem(item)
        
        # Create custom widget with checkbox
        widget = AirfoilListItemWidget(airfoil_name)
        widget.visibility_changed.connect(self.on_visibility_changed)
        
        # Set the item size to fit our custom widget
        item.setSizeHint(widget.sizeHint())
        
        # Set the custom widget for this item
        self.list_widget.setItemWidget(item, widget)
        
        # Store reference to the item and widget
        self.item_widgets[airfoil_name] = (item, widget)
        
        # Select the newly added item
        self.list_widget.setCurrentItem(item)
    
    def on_selection_changed(self, current, previous):
        """Handle selection changes in the list"""
        if current:
            # Get the custom widget for this item
            widget = self.list_widget.itemWidget(current)
            if widget:
                self.airfoil_selected.emit(widget.airfoil_name)
    
    def on_visibility_changed(self, airfoil_name, visible):
        """Handle visibility toggle for an airfoil"""
        self.airfoil_visibility_changed.emit(airfoil_name, visible)
    
    def get_selected_airfoil_name(self):
        """Get the name of the currently selected airfoil"""
        current = self.list_widget.currentItem()
        if current:
            widget = self.list_widget.itemWidget(current)
            if widget:
                return widget.airfoil_name
        return None
    
    def remove_airfoil(self, airfoil_name):
        """Remove an airfoil from the list"""
        if airfoil_name in self.item_widgets:
            item, widget = self.item_widgets[airfoil_name]
            
            # Get the index of the item to be removed
            row = self.list_widget.row(item)
            
            # Remove the item from the list widget
            self.list_widget.takeItem(row)
            
            # Remove from our dictionary
            del self.item_widgets[airfoil_name]
            
            # Return True if the removal was successful
            return True
        
        # Return False if the airfoil wasn't found
        return False
    
    def get_airfoil_names(self):
        """Get a list of all airfoil names in the list"""
        return list(self.item_widgets.keys())

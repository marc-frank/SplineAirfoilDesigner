"""
Custom matplotlib navigation toolbar with improved cursor behavior.
"""
from matplotlib.backends.backend_qt5agg import NavigationToolbar2QT
from PyQt5 import QtGui, QtCore, QtWidgets

class CustomNavigationToolbar(NavigationToolbar2QT):
    """Custom navigation toolbar with improved cursor behavior"""
    def __init__(self, canvas, parent, coordinates=True):
        super().__init__(canvas, parent, coordinates)
        self.is_dragging = False
        self.is_pan_active = False
        self.drag_cursor = QtGui.QCursor(QtCore.Qt.ClosedHandCursor)
        self.default_cursor = QtGui.QCursor(QtCore.Qt.ArrowCursor)
        self._mode = ""  # Internal mode storage
        
        # Set default cursor
        self.canvas.setCursor(self.default_cursor)
        
        # Connect to mouse events
        self.canvas.mpl_connect('button_press_event', self.on_mouse_press)
        self.canvas.mpl_connect('button_release_event', self.on_mouse_release)
        
        # Track pan tool button
        self.pan_action = None
        for action in self.actions():
            if action.text() == 'Pan':
                self.pan_action = action
                break
    
    def on_mouse_press(self, event):
        """Handle mouse press events"""
        if self.is_pan_active and event.button == 1:  # Left button in pan mode
            self.is_dragging = True
            self.canvas.setCursor(self.drag_cursor)
    
    def on_mouse_release(self, event):
        """Handle mouse release events"""
        if event.button == 1 and self.is_dragging:  # Left button release
            self.is_dragging = False
            self.canvas.setCursor(self.default_cursor)
    
    def pan(self, *args):
        """Override pan method to track pan mode and set cursor behavior"""
        super().pan(*args)
        
        # Toggle pan active state based on pan button check state
        if self.pan_action:
            self.is_pan_active = self.pan_action.isChecked()
            if self.is_pan_active:
                self._mode = "pan"
            else:
                self._mode = ""
        
        # Reset drag state and cursor
        self.is_dragging = False
        self.canvas.setCursor(self.default_cursor)

    def zoom(self, *args):
        """Override zoom method to reset drag state and pan active state"""
        super().zoom(*args)
        self.is_dragging = False
        self.is_pan_active = False
        
        # Check if zoom is active
        for action in self.actions():
            if action.text() == 'Zoom' and action.isChecked():
                self._mode = "zoom"
                break
        else:
            self._mode = ""
            
        self.canvas.setCursor(self.default_cursor)

    def home(self, *args):
        """Override home method to maintain cursor state"""
        super().home(*args)
        self.canvas.setCursor(self.default_cursor)

    def press_pan(self, event):
        """Override press_pan to ensure proper cursor setting"""
        super().press_pan(event)
        self.is_dragging = True
        self.canvas.setCursor(self.drag_cursor)

    def release_pan(self, event):
        """Override release_pan to ensure proper cursor reset"""
        super().release_pan(event)
        self.is_dragging = False
        self.canvas.setCursor(self.default_cursor)
    
    # Changed to use getter and setter methods instead of a property
    def get_mode(self):
        """Get the current toolbar mode"""
        return self._mode
    
    def set_mode(self, value):
        """Set the toolbar mode"""
        self._mode = value
        
        # Update internal state based on mode change
        if value == "pan":
            self.is_pan_active = True
        elif value == "":
            self.is_pan_active = False

    # Add a method to ensure spinner controls in the toolbar work correctly
    def configure_subwidgets(self):
        """Configure any additional widgets in the toolbar to work with navigation modes"""
        pass

"""
Theme and styling module for SplineAirfoilDesigner.

This module provides functions to set light or dark themes for the application.
"""

from PyQt5.QtWidgets import QApplication
from PyQt5.QtGui import QPalette, QColor
from PyQt5.QtCore import Qt
import matplotlib.pyplot as plt
import matplotlib as mpl
from matplotlib.figure import Figure

# Store the current theme state
_current_theme = 'light'

def set_dark_theme(app):
    """
    Set dark theme for the application
    
    Args:
        app: QApplication instance
    """
    global _current_theme
    _current_theme = 'dark'
    
    # Create a dark palette
    dark_palette = QPalette()
    
    # Set colors
    dark_palette.setColor(QPalette.Window, QColor(53, 53, 53))
    dark_palette.setColor(QPalette.WindowText, Qt.white)
    dark_palette.setColor(QPalette.Base, QColor(25, 25, 25))
    dark_palette.setColor(QPalette.AlternateBase, QColor(53, 53, 53))
    dark_palette.setColor(QPalette.ToolTipBase, Qt.white)
    dark_palette.setColor(QPalette.ToolTipText, Qt.white)
    dark_palette.setColor(QPalette.Text, Qt.white)
    dark_palette.setColor(QPalette.Button, QColor(53, 53, 53))
    dark_palette.setColor(QPalette.ButtonText, Qt.white)
    dark_palette.setColor(QPalette.BrightText, Qt.red)
    dark_palette.setColor(QPalette.Link, QColor(42, 130, 218))
    dark_palette.setColor(QPalette.Highlight, QColor(42, 130, 218))
    dark_palette.setColor(QPalette.HighlightedText, Qt.black)
    
    # Set the palette
    app.setPalette(dark_palette)
    
    # Set fusion style for better appearance
    app.setStyle("Fusion")
    
    # Additional stylesheet for specific widgets
    app.setStyleSheet("""
        QToolTip { 
            color: #ffffff; 
            background-color: #2a82da; 
            border: 1px solid white; 
        }
        
        QTableView {
            gridline-color: #31363b;
        }
        
        QTabBar::tab {
            background-color: #31363b;
            color: white;
            padding: 8px 16px;
        }
        
        QTabBar::tab:selected {
            background-color: #2a82da;
        }
        
        QWidget[plotBackground="true"] {
            background-color: #353535;
            color: white;
        }
    """)
    
    # Set up matplotlib dark theme parameters - using a more comprehensive approach
    plt.style.use('dark_background')
    
    # Define a more comprehensive dark theme for matplotlib
    dark_params = {
        # Figure params
        'figure.facecolor': '#353535',
        'figure.edgecolor': '#353535',
        'savefig.facecolor': '#353535',
        'savefig.edgecolor': '#353535',
        
        # Axes params
        'axes.facecolor': '#353535',
        'axes.edgecolor': 'white',
        'axes.labelcolor': 'white',
        'axes.grid': True,
        'axes.grid.which': 'both',
        'axes.spines.top': True,
        'axes.spines.right': True,
        'axes.spines.bottom': True,
        'axes.spines.left': True,
        'axes.linewidth': 0.8,
        'axes.titlecolor': 'white',
        
        # Grid params
        'grid.color': '#555555',
        'grid.linestyle': '--',
        'grid.linewidth': 0.5,
        'grid.alpha': 0.8,
        
        # Text params
        'text.color': 'white',
        
        # Tick params
        'xtick.color': 'white',
        'ytick.color': 'white',
        'xtick.labelcolor': 'white',
        'ytick.labelcolor': 'white',
        'xtick.direction': 'in',
        'ytick.direction': 'in',
        'xtick.minor.visible': True,
        'ytick.minor.visible': True,
        
        # Legend params
        'legend.facecolor': '#353535',
        'legend.edgecolor': '#555555',
        'legend.framealpha': 0.8,
        'legend.fontsize': 'medium',
        'legend.title_fontsize': 'medium',
        
        # Line params
        'lines.color': 'white',
        'patch.edgecolor': 'white',
        
        # Font params
        'font.size': 10.0,
    }
    
    # Update matplotlib params
    mpl.rcParams.update(dark_params)

def set_light_theme(app):
    """
    Set light theme for the application (system default)
    
    Args:
        app: QApplication instance
    """
    global _current_theme
    _current_theme = 'light'
    
    # Reset to default palette
    app.setPalette(app.style().standardPalette())
    
    # Reset style
    app.setStyle("Fusion")
    
    # Clear any custom stylesheet
    app.setStyleSheet("")
    
    # Reset matplotlib to default theme
    plt.style.use('default')
    
    # Define a more comprehensive light theme for matplotlib
    light_params = {
        # Figure params
        'figure.facecolor': 'white',
        'figure.edgecolor': 'white',
        'savefig.facecolor': 'white',
        'savefig.edgecolor': 'white',
        
        # Axes params
        'axes.facecolor': 'white',
        'axes.edgecolor': 'black',
        'axes.labelcolor': 'black',
        'axes.grid': True,
        'axes.grid.which': 'both',
        'axes.spines.top': True,
        'axes.spines.right': True,
        'axes.spines.bottom': True,
        'axes.spines.left': True,
        'axes.linewidth': 0.8,
        'axes.titlecolor': 'black',
        
        # Grid params
        'grid.color': '#cccccc',
        'grid.linestyle': '--',
        'grid.linewidth': 0.5,
        'grid.alpha': 0.5,
        
        # Text params
        'text.color': 'black',
        
        # Tick params
        'xtick.color': 'black',
        'ytick.color': 'black',
        'xtick.labelcolor': 'black',
        'ytick.labelcolor': 'black',
        'xtick.direction': 'in',
        'ytick.direction': 'in',
        'xtick.minor.visible': True,
        'ytick.minor.visible': True,
        
        # Legend params
        'legend.facecolor': 'white',
        'legend.edgecolor': '#cccccc',
        'legend.framealpha': 0.8,
        'legend.fontsize': 'medium',
        'legend.title_fontsize': 'medium',
        
        # Line params
        'lines.color': 'black',
        'patch.edgecolor': 'black',
        
        # Font params
        'font.size': 10.0,
    }
    
    # Update matplotlib params
    mpl.rcParams.update(light_params)

def toggle_theme(app, use_dark_mode):
    """
    Toggle between light and dark themes
    
    Args:
        app: QApplication instance
        use_dark_mode: Boolean flag indicating whether to use dark mode
    """
    if use_dark_mode:
        set_dark_theme(app)
    else:
        set_light_theme(app)
        
def create_figure_with_theme():
    """
    Create a new matplotlib Figure object with the current theme settings.
    This ensures that new figures follow the current theme.
    
    Returns:
        A matplotlib Figure object with the current theme settings
    """
    fig = Figure()
    
    # Apply current theme colors to figure
    if _current_theme == 'dark':
        fig.patch.set_facecolor('#353535')
    else:
        fig.patch.set_facecolor('white')
    
    return fig

def get_current_theme():
    """
    Get the current theme name
    
    Returns:
        'dark' or 'light'
    """
    return _current_theme

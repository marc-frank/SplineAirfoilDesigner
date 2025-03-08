from geomdl import fitting
import numpy as np
import matplotlib.pyplot as plt

def mouse_wheel_zoom(canvas, ax):
    """Enable zooming with the mouse wheel."""
    def zoom_function(event):
        # Ignore zoom if cursor is outside plot
        if event.xdata is None or event.ydata is None:
            return
            
        # Set zoom factor based on scroll direction
        zoom = 1.2 if event.button == 'down' else 1/1.2 if event.button == 'up' else 1
        
        # Get current axis limits
        xlim, ylim = ax.get_xlim(), ax.get_ylim()
        
        # Calculate position ratios
        x_ratio = (event.xdata - xlim[0]) / (xlim[1] - xlim[0])
        y_ratio = (event.ydata - ylim[0]) / (ylim[1] - ylim[0])
        
        # Set new axis limits
        new_width = (xlim[1] - xlim[0]) * zoom
        new_height = (ylim[1] - ylim[0]) * zoom
        ax.set_xlim([event.xdata - x_ratio * new_width, event.xdata + (1-x_ratio) * new_width])
        ax.set_ylim([event.ydata - y_ratio * new_height, event.ydata + (1-y_ratio) * new_height])
        
        canvas.draw_idle()
        
    canvas.mpl_connect('scroll_event', zoom_function)

def load_airfoil_dat(filename):
    """
    Load airfoil data from a .dat file
    
    Parameters:
        filename (str): Path to the .dat file
        
    Returns:
        list: List of [x, y] coordinates
    """
    with open(filename, 'r') as f:
        # Skip the first line (header)
        next(f)
        # Read all data points
        points = []
        for line in f:
            try:
                values = line.strip().split()
                if len(values) == 2:
                    x, y = float(values[0]), float(values[1])
                    points.append([x, y])
            except ValueError:
                continue
    return points

# points = load_airfoil_dat("PW 2019 3m.dat")
points = load_airfoil_dat("AG34.dat")
degree = 3
interpol_curve = fitting.interpolate_curve(points, degree=degree)
print(interpol_curve._control_points_size)

for number_of_control_points in range(max(4, degree+1), 100):
    # degree = number_of_control_points - 1
    degree = degree

    # Do global curve approximation
    curve = fitting.approximate_curve(points, degree=degree, ctrlpts_size=number_of_control_points)
    
    # Prepare points
    curve.delta = 0.0001
    evalpts = np.array(curve.evalpts)
    ctrlpts = np.array(curve.ctrlpts)
    pts = np.array(points)
    
    # print(curve.data)

    # Plot points together on the same graph
    fig = plt.figure(figsize=(10, 8), dpi=96)
    ax = fig.add_subplot(111)

    plt.plot(
        evalpts[:, 0],
        evalpts[:, 1],
        color="black",
        linestyle="-",
        )
    plt.plot(
        ctrlpts[:, 0],
        ctrlpts[:, 1],
        color="grey",
        alpha=0.5,
        linestyle="--",
        marker="o",
        markersize=5
        )
    plt.plot(
        pts[:, 0],
        pts[:, 1],
        linestyle="",
        color="red",
        marker="o",
        markersize=2
        )
    
    plt.title(f"Number of Control Points = {number_of_control_points}, Degree = {degree}")
    plt.axis('equal')
    plt.tight_layout()
    
    # Apply mouse wheel zoom functionality
    mouse_wheel_zoom(fig.canvas, ax)
    
    plt.show()